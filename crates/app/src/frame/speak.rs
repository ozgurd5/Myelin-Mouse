//! What a screen reader is told, through UI Automation. Everything it asks for is read from the same nodes that are
//! drawn. Nothing of this is loaded before somebody asks.

#![allow(non_upper_case_globals)] // The names are those of Windows.

use windows::core::{implement, Error, IUnknown, Interface, Result, BOOL, BSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, SAFEARRAY};
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::*;

use super::state::{Input, State, Told, Which};
use super::{frame, Frame};
use crate::controls::group;
use crate::controls::node::{holds, Action, Id, Node, Role, Value, What};
use crate::controls::range::Range;

/// One node, or the window that holds them (`None`).
#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot,
    IInvokeProvider,
    IRangeValueProvider,
    ISelectionItemProvider,
    ISelectionProvider,
    IToggleProvider,
    IExpandCollapseProvider,
    IValueProvider
)]
struct Speaker {
    which: Which,
    window: HWND,
    id: Option<Id>,
}

/// "There is none": for Windows that is a success with nothing in it.
fn none<T>() -> Result<T> {
    Err(Error::empty())
}

fn gone() -> Error {
    Error::from_hresult(windows::core::HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}

impl Speaker {
    fn read<R>(&self, look: impl FnOnce(&State) -> R) -> Result<R> {
        frame().and_then(|frame| frame.read(look)).ok_or_else(gone)
    }

    /// What the node says; an error when it is not there any more.
    fn node<R>(&self, look: impl FnOnce(&Node) -> R) -> Result<R> {
        let id = self.id.ok_or_else(gone)?;
        self.read(|s| s.node(self.which, id).map(look))?.ok_or_else(gone)
    }

    fn other(&self, id: Option<Id>) -> Self {
        Self { id, ..*self }
    }

    fn act(&self, what: What) -> Result<()> {
        let id = self.id.ok_or_else(gone)?;
        if !self.node(|n| n.enabled)? {
            return Err(Error::from_hresult(windows::core::HRESULT(UIA_E_ELEMENTNOTENABLED as i32)));
        }
        frame().ok_or_else(gone)?.input(Input::Acted(self.which, Action { id, what }));
        Ok(())
    }

    /// In pixels of the screen, as far as it is in sight.
    fn place(&self) -> Result<UiaRect> {
        let window = super::win::place_of(self.window);
        let r = match self.id {
            None => window,
            Some(_) => {
                let down = self.read(|s| s.surface(self.which).map_or(0, |surface| surface.down))?;
                let r = self.node(|n| n.place)?;
                let corner = super::win::on_screen(self.window, r.left, r.top - down);
                RECT {
                    left: corner.x,
                    top: corner.y,
                    right: corner.x + r.right - r.left,
                    bottom: corner.y + r.bottom - r.top,
                }
            }
        };
        let f = f64::from;
        Ok(UiaRect { left: f(r.left), top: f(r.top), width: f(r.right - r.left), height: f(r.bottom - r.top) })
    }
}

impl IRawElementProviderSimple_Impl for Speaker_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        // Asked on the thread of the window, so that no second thread touches anything.
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        let Some(id) = self.id else { return none() };
        let has = self.node(|n| match pattern {
            UIA_InvokePatternId => matches!(n.role, Role::Button | Role::Link | Role::Drop),
            UIA_RangeValuePatternId => matches!(n.value, Value::Range(_)),
            UIA_ValuePatternId => matches!(n.value, Value::Range(_) | Value::Words(_)),
            UIA_SelectionItemPatternId => group::is_member(n),
            UIA_SelectionPatternId => matches!(n.role, Role::List | Role::Group),
            UIA_TogglePatternId => matches!(n.value, Value::Ticked(_)),
            UIA_ExpandCollapsePatternId => matches!(n.value, Value::Open(_)),
            _ => false,
        })?;
        if !has {
            return none();
        }
        let speaker = self.other(Some(id));
        match pattern {
            UIA_InvokePatternId => IInvokeProvider::from(speaker).cast(),
            UIA_RangeValuePatternId => IRangeValueProvider::from(speaker).cast(),
            UIA_ValuePatternId => IValueProvider::from(speaker).cast(),
            UIA_SelectionItemPatternId => ISelectionItemProvider::from(speaker).cast(),
            UIA_TogglePatternId => IToggleProvider::from(speaker).cast(),
            UIA_ExpandCollapsePatternId => IExpandCollapseProvider::from(speaker).cast(),
            _ => ISelectionProvider::from(speaker).cast(),
        }
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let Some(id) = self.id else {
            return Ok(match property {
                // The name of the main window is its title; the page is named by its screen.
                UIA_NamePropertyId if self.which == Which::Page => self.read(|s| s.now.name())?.into(),
                UIA_ControlTypePropertyId if self.which == Which::Page => UIA_PaneControlTypeId.0.into(),
                _ => VARIANT::default(),
            });
        };
        let focused = self.read(|s| s.focus == (self.which, id))? && property == UIA_HasKeyboardFocusPropertyId;
        let hidden = self.read(|s| {
            let (surface, node) = (s.surface(self.which)?, s.node(self.which, id)?);
            Some(self.which != Which::Main && !holds_some(node, surface.down, surface.seen))
        })?;
        if matches!(property, UIA_PositionInSetPropertyId | UIA_SizeOfSetPropertyId) {
            // Which of how many choices it is.
            let place = self.read(|s| {
                let nodes = &s.surface(self.which)?.nodes;
                let parent = nodes.iter().find(|n| n.id == id && group::is_member(n))?.parent;
                let all: Vec<Id> = nodes.iter().filter(|n| n.parent == parent).map(|n| n.id).collect();
                Some((all.iter().position(|one| *one == id)? as i32 + 1, all.len() as i32))
            })?;
            return Ok(place.map_or_else(VARIANT::default, |(at, count)| {
                if property == UIA_PositionInSetPropertyId { at } else { count }.into()
            }));
        }
        self.node(|n| match property {
            UIA_HelpTextPropertyId => n.help.as_deref().map_or_else(VARIANT::default, |text| BSTR::from(text).into()),
            UIA_NamePropertyId => BSTR::from(&n.name).into(),
            UIA_ControlTypePropertyId => control_type(n).0.into(),
            UIA_AutomationIdPropertyId => BSTR::from(automation_id(id)).into(),
            UIA_IsEnabledPropertyId => n.enabled.into(),
            UIA_IsKeyboardFocusablePropertyId => (n.stop || (n.enabled && group::is_member(n))).into(),
            UIA_HasKeyboardFocusPropertyId => focused.into(),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => true.into(),
            UIA_IsOffscreenPropertyId => hidden.unwrap_or(false).into(),
            UIA_HeadingLevelPropertyId if n.role == Role::Heading => HeadingLevel2.0.into(),
            UIA_LiveSettingPropertyId => match n.role {
                Role::Note { urgent: true } => Assertive.0.into(),
                Role::Note { urgent: false } | Role::Status => Polite.0.into(),
                _ => Off.0.into(),
            },
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        if self.id.is_some() {
            return none();
        }
        // SAFETY: only a number is passed.
        unsafe { UiaHostProviderFromHwnd(self.window) }
    }
}

/// The number under which it is known outside.
pub(super) fn number_of(id: Id) -> i32 {
    let sum = id.0.bytes().fold(id.1 as u32, |sum, b| sum.wrapping_mul(31).wrapping_add(u32::from(b)));
    (sum & 0x7FFF_FFFF) as i32
}

pub(super) fn automation_id(id: Id) -> String {
    if id.1 == 0 {
        id.0.to_owned()
    } else {
        format!("{}.{}", id.0, id.1)
    }
}

pub(super) fn holds_some(node: &Node, down: i32, seen: i32) -> bool {
    node.place.bottom > down && node.place.top < down + seen
}

pub(super) fn control_type(node: &Node) -> UIA_CONTROLTYPE_ID {
    match node.role {
        Role::Words | Role::Heading | Role::Note { .. } | Role::Status | Role::Shade => UIA_TextControlTypeId,
        Role::Button | Role::Drop => UIA_ButtonControlTypeId,
        Role::Link => UIA_HyperlinkControlTypeId,
        Role::Check => UIA_CheckBoxControlTypeId,
        Role::Group => UIA_GroupControlTypeId,
        Role::Choice => UIA_RadioButtonControlTypeId,
        Role::List => UIA_ListControlTypeId,
        Role::Row | Role::Option => UIA_ListItemControlTypeId,
        Role::Slider => UIA_SliderControlTypeId,
        Role::Field | Role::Recorder => UIA_EditControlTypeId,
        Role::Picture => UIA_ImageControlTypeId,
    }
}

impl IRawElementProviderFragment_Impl for Speaker_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let to = self.read(|s| {
            let nodes = &s.surface(self.which)?.nodes;
            let parent = self.id.map(|id| nodes.iter().find(|n| n.id == id).and_then(|n| n.parent));
            let inside =
                |holder: Option<Id>| nodes.iter().filter(move |n| n.parent == holder && n.is_told()).map(|n| n.id);
            match direction {
                NavigateDirection_FirstChild => inside(self.id).next().map(Some),
                NavigateDirection_LastChild => inside(self.id).next_back().map(Some),
                // Of the window itself Windows knows parent and neighbors.
                NavigateDirection_Parent => parent,
                _ => {
                    let around: Vec<Id> = inside(parent?).collect();
                    let at = around.iter().position(|&id| Some(id) == self.id)?;
                    let next =
                        if direction == NavigateDirection_NextSibling { at.checked_add(1) } else { at.checked_sub(1) };
                    around.get(next?).copied().map(Some)
                }
            }
        })?;
        match to {
            Some(id) => Ok(self.other(id).into()),
            None => none(),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // The window has the one Windows gave it.
        let Some(id) = self.id else { return Ok(std::ptr::null_mut()) };
        let numbers = [UiaAppendRuntimeId as i32, number_of(id)];
        // SAFETY: the array has room for both numbers, which live until the calls return; who asked takes the array.
        unsafe {
            let array = SafeArrayCreateVector(VT_I4, 0, 2);
            for (i, number) in (0..).zip(&numbers) {
                SafeArrayPutElement(array, &i, (&raw const *number).cast())?;
            }
            Ok(array)
        }
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        self.place()
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        frame().ok_or_else(gone)?.input(Input::Focus(self.which, self.id));
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.other(None).into())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Speaker_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let mut p = POINT { x: x as i32, y: y as i32 };
        // SAFETY: the point lives here.
        let _ = unsafe { ScreenToClient(self.window, &mut p) };
        let id = self.read(|s| {
            let surface = s.surface(self.which)?;
            let under = |n: &&Node| n.is_told() && holds(&n.place, p.x, p.y + surface.down);
            surface.nodes.iter().rev().find(under).map(|n| n.id)
        })?;
        Ok(self.other(id).into())
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let id = self.read(|s| {
            (s.focus.0 == self.which && s.node(s.focus.0, s.focus.1).is_some_and(Node::is_told)).then_some(s.focus.1)
        })?;
        match id {
            Some(id) => Ok(self.other(Some(id)).into()),
            None => none(),
        }
    }
}

impl IInvokeProvider_Impl for Speaker_Impl {
    fn Invoke(&self) -> Result<()> {
        self.press()
    }
}

impl IRangeValueProvider_Impl for Speaker_Impl {
    fn SetValue(&self, to: f64) -> Result<()> {
        let to = self.node(|n| if let Value::Range(range) = &n.value { range.nearest(to) } else { to })?;
        self.act(What::Slid(to))
    }

    fn Value(&self) -> Result<f64> {
        let id = self.id.ok_or_else(gone)?;
        self.read(|s| s.number(self.which, id))?.map(|(at, _)| at).ok_or_else(gone)
    }

    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok((!self.node(|n| n.enabled)?).into())
    }

    fn Maximum(&self) -> Result<f64> {
        self.range(|r| r.high)
    }

    fn Minimum(&self) -> Result<f64> {
        self.range(|r| r.low)
    }

    fn LargeChange(&self) -> Result<f64> {
        self.range(Range::large)
    }

    fn SmallChange(&self) -> Result<f64> {
        self.range(|r| r.step)
    }
}

impl Speaker {
    fn range(&self, look: impl FnOnce(&Range) -> f64) -> Result<f64> {
        self.node(|n| if let Value::Range(range) = &n.value { Some(look(range)) } else { None })?.ok_or_else(gone)
    }
}

impl IValueProvider_Impl for Speaker_Impl {
    /// The words of a slider are only read; it is moved as a number.
    fn SetValue(&self, _: &windows::core::PCWSTR) -> Result<()> {
        Err(Error::from_hresult(windows::core::HRESULT(UIA_E_NOTSUPPORTED as i32)))
    }

    fn Value(&self) -> Result<BSTR> {
        let id = self.id.ok_or_else(gone)?;
        if let Some((_, words)) = self.read(|s| s.number(self.which, id))? {
            return Ok(BSTR::from(words));
        }
        self.node(|n| if let Value::Words(words) = &n.value { BSTR::from(words) } else { BSTR::new() })
    }

    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(true.into())
    }
}

impl IToggleProvider_Impl for Speaker_Impl {
    fn Toggle(&self) -> Result<()> {
        self.act(What::Pressed)
    }

    fn ToggleState(&self) -> Result<ToggleState> {
        self.node(|n| if n.value == Value::Ticked(true) { ToggleState_On } else { ToggleState_Off })
    }
}

impl IExpandCollapseProvider_Impl for Speaker_Impl {
    fn Expand(&self) -> Result<()> {
        self.open(true)
    }

    fn Collapse(&self) -> Result<()> {
        self.open(false)
    }

    fn ExpandCollapseState(&self) -> Result<ExpandCollapseState> {
        self.node(|n| {
            if n.value == Value::Open(true) {
                ExpandCollapseState_Expanded
            } else {
                ExpandCollapseState_Collapsed
            }
        })
    }
}

impl Speaker {
    fn open(&self, wanted: bool) -> Result<()> {
        if self.node(|n| n.value != Value::Open(wanted))? {
            self.press()?;
        }
        Ok(())
    }

    /// It must return at once, and a button can open a menu that waits.
    fn press(&self) -> Result<()> {
        let id = self.id.ok_or_else(gone)?;
        if !self.node(Node::is_usable)? {
            return Err(Error::from_hresult(windows::core::HRESULT(UIA_E_ELEMENTNOTENABLED as i32)));
        }
        frame().ok_or_else(gone)?.press_soon(self.which, id);
        Ok(())
    }
}

impl ISelectionItemProvider_Impl for Speaker_Impl {
    fn Select(&self) -> Result<()> {
        self.act(What::Pressed)
    }

    fn AddToSelection(&self) -> Result<()> {
        self.act(What::Pressed)
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        // One of them is always chosen.
        Err(Error::from_hresult(windows::core::HRESULT(UIA_E_INVALIDOPERATION as i32)))
    }

    fn IsSelected(&self) -> Result<BOOL> {
        Ok(self.node(|n| n.value == Value::Chosen(true))?.into())
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        match self.node(|n| n.parent)? {
            Some(list) => Ok(self.other(Some(list)).into()),
            None => none(),
        }
    }
}

impl ISelectionProvider_Impl for Speaker_Impl {
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        let chosen = self.read(|s| {
            let nodes = &s.surface(self.which)?.nodes;
            nodes.iter().find(|n| n.parent == self.id && n.value == Value::Chosen(true)).map(|n| n.id)
        })?;
        let Some(id) = chosen else { return Ok(std::ptr::null_mut()) };
        let one: IRawElementProviderSimple = self.other(Some(id)).into();
        // SAFETY: the array has room for one interface, and takes a reference of its own.
        unsafe {
            let array = SafeArrayCreateVector(windows::Win32::System::Variant::VT_UNKNOWN, 0, 1);
            SafeArrayPutElement(array, &0, one.as_raw())?;
            Ok(array)
        }
    }

    fn CanSelectMultiple(&self) -> Result<BOOL> {
        Ok(false.into())
    }

    fn IsSelectionRequired(&self) -> Result<BOOL> {
        // The mouse may hold something that is none of them.
        let has_one = self.read(|s| {
            let nodes = s.surface(self.which).map(|s| s.nodes.as_slice()).unwrap_or_default();
            nodes.iter().any(|n| n.parent == self.id && n.value == Value::Chosen(true))
        })?;
        Ok((has_one && self.node(|n| n.role == Role::List)?).into())
    }
}

impl Frame {
    /// The answer to `WM_GETOBJECT`.
    pub(super) fn object(&self, window: HWND, which: Which, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        if lp.0 as i32 != UiaRootObjectId {
            return None;
        }
        if !self.read(|s| s.is_read)? {
            // SAFETY: on the thread of the window, once; that somebody did it before does no harm.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            self.with(|s| s.is_read = true);
            self.name_fields();
        }
        let speaker: IRawElementProviderSimple = Speaker { which, window, id: None }.into();
        // SAFETY: the parameters are those of the message.
        Some(unsafe { UiaReturnRawElementProvider(window, wp, lp, &speaker) })
    }

    /// The window goes: nobody may ask for it any more.
    pub(super) fn forget_object(&self, window: HWND) {
        if self.read(|s| s.is_read) == Some(true) {
            // SAFETY: with nothing in it this tells Windows to let go.
            unsafe { UiaReturnRawElementProvider(window, WPARAM(0), LPARAM(0), None) };
        }
    }

    fn speaker(&self, which: Which, id: Option<Id>) -> Option<IRawElementProviderSimple> {
        let (window, is_read) = self.read(|s| (s.window(which), s.is_read))?;
        is_read.then_some(Speaker { which, window: window?, id }.into())
    }

    pub(super) fn tell_focus(&self, which: Which, id: Id) {
        // A field tells it by itself.
        if self.read(|s| s.node(which, id).is_some_and(Node::is_told)) == Some(true) {
            self.tell(vec![Told::Focus(which, id)]);
        }
    }

    pub(super) fn tell(&self, told: Vec<Told>) {
        // Whoever listens can ask back while an event is raised, so nothing is held here.
        for one in told {
            // SAFETY: the provider and the values live until the calls return.
            let _ = unsafe {
                match one {
                    Told::Focus(which, id) => {
                        let Some(speaker) = self.speaker(which, Some(id)) else { continue };
                        UiaRaiseAutomationEvent(&speaker, UIA_AutomationFocusChangedEventId)
                    }
                    Told::Chosen(which, id) => {
                        let Some(speaker) = self.speaker(which, Some(id)) else { continue };
                        UiaRaiseAutomationEvent(&speaker, UIA_SelectionItem_ElementSelectedEventId)
                    }
                    Told::Changed(which) => {
                        let Some(speaker) = self.speaker(which, None) else { continue };
                        UiaRaiseStructureChangedEvent(
                            &speaker,
                            StructureChangeType_ChildrenInvalidated,
                            std::ptr::null_mut(),
                            0,
                        )
                    }
                    Told::Said { which, id, text, urgent } => {
                        let Some(speaker) = self.speaker(which, Some(id)) else { continue };
                        let how = if urgent {
                            NotificationProcessing_ImportantAll
                        } else {
                            NotificationProcessing_MostRecent
                        };
                        let kind = NotificationKind_ActionCompleted;
                        UiaRaiseNotificationEvent(&speaker, kind, how, &BSTR::from(text), &BSTR::from("note"))
                    }
                    Told::Value(which, id) | Told::Name(which, id) | Told::Enabled(which, id) => {
                        let Some(speaker) = self.speaker(which, Some(id)) else { continue };
                        let value =
                            self.read(|s| s.node(which, id).map(|n| (n.value.clone(), n.name.clone(), n.enabled)));
                        let Some((value, name, enabled)) = value.flatten() else { continue };
                        let number = self.read(|s| s.number(which, id)).flatten();
                        let changed = |property, now: VARIANT| {
                            UiaRaiseAutomationPropertyChangedEvent(&speaker, property, &VARIANT::default(), &now)
                        };
                        match (&one, value) {
                            (Told::Name(..), _) => changed(UIA_NamePropertyId, BSTR::from(name).into()),
                            (Told::Enabled(..), _) => changed(UIA_IsEnabledPropertyId, enabled.into()),
                            (_, Value::Range(_)) => {
                                let Some((at, words)) = number else { continue };
                                let _ = changed(UIA_ValueValuePropertyId, BSTR::from(words).into());
                                changed(UIA_RangeValueValuePropertyId, at.into())
                            }
                            (_, Value::Ticked(on)) => {
                                let now = if on { ToggleState_On } else { ToggleState_Off };
                                changed(UIA_ToggleToggleStatePropertyId, now.0.into())
                            }
                            (_, Value::Open(open)) => {
                                let now =
                                    if open { ExpandCollapseState_Expanded } else { ExpandCollapseState_Collapsed };
                                changed(UIA_ExpandCollapseExpandCollapseStatePropertyId, now.0.into())
                            }
                            (_, Value::Words(words)) => changed(UIA_ValueValuePropertyId, BSTR::from(words).into()),
                            _ => continue,
                        }
                    }
                }
            };
        }
    }

    /// Windows' own fields know everything about themselves but what they are for.
    pub(super) fn name_fields(&self) {
        use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
        let names = self.read(|s| {
            let nodes = s.surface(Which::Page).map(|page| page.nodes.as_slice()).unwrap_or_default();
            nodes.iter().filter(|n| n.has_window()).map(|n| (n.id, n.name.clone())).collect::<Vec<_>>()
        });
        let Ok(mut fields) = self.fields.try_borrow_mut() else { return };
        let mut windows: Vec<(HWND, String)> = Vec::new();
        for (id, name) in names.into_iter().flatten() {
            if let Some(field) = fields.iter_mut().find(|f| f.id == id && f.named != name) {
                field.named.clone_from(&name);
                windows.push((field.window, name));
            }
        }
        drop(fields);
        if windows.is_empty() {
            return;
        }
        // SAFETY: COM is there since the first question; the texts live until the calls return.
        unsafe {
            let Ok(names) = CoCreateInstance::<_, IAccPropServices>(&CAccPropServices, None, CLSCTX_INPROC_SERVER)
            else {
                return;
            };
            for (window, name) in windows {
                let name = super::win::wide(&name);
                let name = windows::core::PCWSTR(name.as_ptr());
                // The window itself, as an object of the older interface that this one builds upon.
                const CLIENT: u32 = -4i32 as u32;
                let _ = names.SetHwndPropStr(window, CLIENT, 0, PROPID_ACC_NAME, name);
            }
        }
    }
}

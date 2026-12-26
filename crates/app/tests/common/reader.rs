//! Reads the program as a screen reader does: from another process, through UI Automation.

use std::cell::Cell;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, MutexGuard, PoisonError};

use windows::core::{implement, Interface, Ref, Result};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Ole::{SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetUBound};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;

/// Several readers in one program get in each other's way (they fail with "Unspecified error"), so they take turns.
static TURN: Mutex<()> = Mutex::new(());

thread_local! {
    /// Whether this thread has its turn already.
    static MINE: Cell<bool> = const { Cell::new(false) };
}

/// Another reader on the same thread is none beside it, and does not wait for its own turn.
struct Turn(Option<MutexGuard<'static, ()>>);

impl Turn {
    fn take() -> Self {
        Self((!MINE.replace(true)).then(|| TURN.lock().unwrap_or_else(PoisonError::into_inner)))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if self.0.is_some() {
            MINE.set(false);
        }
    }
}

pub struct Reader {
    automation: IUIAutomation,
    _turn: Turn,
}

/// What it was told of by itself.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    Value(String, f64),
    Focus(String),
    Said(String, bool),
}

#[implement(
    IUIAutomationPropertyChangedEventHandler,
    IUIAutomationFocusChangedEventHandler,
    IUIAutomationNotificationEventHandler
)]
struct Ear(Sender<Heard>);

impl IUIAutomationPropertyChangedEventHandler_Impl for Ear_Impl {
    fn HandlePropertyChangedEvent(
        &self,
        sender: Ref<IUIAutomationElement>,
        _: UIA_PROPERTY_ID,
        now: &VARIANT,
    ) -> Result<()> {
        if let (Some(element), Ok(value)) = (sender.as_ref(), f64::try_from(now)) {
            let _ = self.0.send(Heard::Value(name(element), value));
        }
        Ok(())
    }
}

impl IUIAutomationFocusChangedEventHandler_Impl for Ear_Impl {
    fn HandleFocusChangedEvent(&self, sender: Ref<IUIAutomationElement>) -> Result<()> {
        if let Some(element) = sender.as_ref() {
            let _ = self.0.send(Heard::Focus(name(element)));
        }
        Ok(())
    }
}

impl IUIAutomationNotificationEventHandler_Impl for Ear_Impl {
    fn HandleNotificationEvent(
        &self,
        _: Ref<IUIAutomationElement>,
        _: NotificationKind,
        how: NotificationProcessing,
        text: &windows::core::BSTR,
        _: &windows::core::BSTR,
    ) -> Result<()> {
        let _ = self.0.send(Heard::Said(text.to_string(), how == NotificationProcessing_ImportantAll));
        Ok(())
    }
}

pub fn name(element: &IUIAutomationElement) -> String {
    // SAFETY: a call of a counted interface.
    unsafe { element.CurrentName() }.map(|n| n.to_string()).unwrap_or_default()
}

pub fn role(element: &IUIAutomationElement) -> UIA_CONTROLTYPE_ID {
    // SAFETY: as in `name`.
    unsafe { element.CurrentControlType() }.unwrap_or_default()
}

/// What it hears of would otherwise go on for as long as the test program runs.
impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: a call of a counted interface. It takes away only what this object asked for.
        let _ = unsafe { self.automation.RemoveAllEventHandlers() };
    }
}

impl Reader {
    pub fn new() -> Self {
        let turn = Turn::take();
        // SAFETY: once more on a thread that has it does no harm.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).expect("UI Automation");
            // Whatever is used would first be given the keyboard, and that takes two seconds in a window that is not in
            // front. Windows keeps one connection from this test program to each program, and there the setting of
            // whoever came first counts for all: see `listen_to_keyboard`.
            let newer: IUIAutomation2 = automation.cast().expect("a newer Windows");
            newer.SetAutoSetFocus(false).expect("the keyboard stays where it is");
            Self { automation, _turn: turn }
        }
    }

    pub fn window(&self, window: HWND) -> IUIAutomationElement {
        // SAFETY: only a number is passed.
        unsafe { self.automation.ElementFromHandle(window) }.expect("the window")
    }

    /// Everything in a window, in its order.
    pub fn all(&self, window: HWND) -> Vec<IUIAutomationElement> {
        // SAFETY: calls of counted interfaces.
        unsafe {
            let condition = self.automation.ControlViewCondition().expect("a condition");
            let found = self.window(window).FindAll(TreeScope_Descendants, &condition).expect("its parts");
            (0..found.Length().expect("a number")).map(|i| found.GetElement(i).expect("a part")).collect()
        }
    }

    /// Role and name of everything in a window, fetched at once: much quicker than asking for each.
    pub fn seen(&self, window: HWND) -> Vec<(UIA_CONTROLTYPE_ID, String, IUIAutomationElement)> {
        // SAFETY: calls of counted interfaces.
        unsafe {
            let wanted = self.automation.CreateCacheRequest().expect("a request");
            wanted.AddProperty(UIA_NamePropertyId).expect("the names");
            wanted.AddProperty(UIA_ControlTypePropertyId).expect("the roles");
            wanted.AddProperty(UIA_HasKeyboardFocusPropertyId).expect("where the keyboard is");
            let condition = self.automation.ControlViewCondition().expect("a condition");
            let found =
                self.window(window).FindAllBuildCache(TreeScope_Descendants, &condition, &wanted).expect("its parts");
            (0..found.Length().expect("a number"))
                .map(|i| {
                    let part = found.GetElement(i).expect("a part");
                    let name = part.CachedName().map(|n| n.to_string()).unwrap_or_default();
                    (part.CachedControlType().unwrap_or_default(), name, part)
                })
                .collect()
        }
    }

    pub fn find(&self, window: HWND, kind: UIA_CONTROLTYPE_ID, wanted: &str) -> Option<IUIAutomationElement> {
        self.seen(window).into_iter().find(|(k, name, _)| *k == kind && name == wanted).map(|(.., part)| part)
    }

    /// The number under which the program knows it.
    pub fn number(&self, element: &IUIAutomationElement) -> i32 {
        // SAFETY: the array is made for us, and the number of its last place is asked first; both live here.
        unsafe {
            let array = element.GetRuntimeId().expect("its number");
            let last = SafeArrayGetUBound(array, 1).expect("its places");
            let mut number = 0i32;
            SafeArrayGetElement(array, &last, (&raw mut number).cast()).expect("the last one");
            let _ = SafeArrayDestroy(array);
            number
        }
    }

    /// `None` where it does not offer that.
    pub fn pattern<T: Interface>(&self, element: &IUIAutomationElement, which: UIA_PATTERN_ID) -> Option<T> {
        // SAFETY: a call of a counted interface.
        unsafe { element.GetCurrentPatternAs(which) }.ok()
    }

    /// Hears of values and of messages from now on.
    pub fn listen(&self, window: HWND) -> Receiver<Heard> {
        self.hear(window, false)
    }

    /// Of the keyboard too. That cannot be had for one window: Windows then connects to every program that starts, with
    /// an object of its own that gives the keyboard to whatever is used. In the programs of other tests a press would
    /// move the keyboard, so such a test begins with `hidden_alone()`.
    #[track_caller]
    pub fn listen_to_keyboard(&self, window: HWND) -> Receiver<Heard> {
        assert!(super::is_alone(), "whoever hears of the keyboard begins with hidden_alone()");
        self.hear(window, true)
    }

    fn hear(&self, window: HWND, keyboard: bool) -> Receiver<Heard> {
        let (tell, heard) = channel();
        let element = self.window(window);
        // SAFETY: calls of counted interfaces; the array holds one property.
        unsafe {
            let ear = Ear(tell.clone());
            let values: IUIAutomationPropertyChangedEventHandler = ear.into();
            self.automation
                .AddPropertyChangedEventHandlerNativeArray(
                    &element,
                    TreeScope_Subtree,
                    None,
                    &values,
                    &[UIA_RangeValueValuePropertyId],
                )
                .expect("to hear of values");
            if keyboard {
                let focus: IUIAutomationFocusChangedEventHandler = Ear(tell.clone()).into();
                self.automation.AddFocusChangedEventHandler(None, &focus).expect("to hear of the keyboard");
            }
            let said: IUIAutomationNotificationEventHandler = Ear(tell).into();
            let newer: IUIAutomation5 = self.automation.cast().expect("a newer Windows");
            newer.AddNotificationEventHandler(&element, TreeScope_Subtree, None, &said).expect("to hear of messages");
        }
        heard
    }
}

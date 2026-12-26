//! The link to Razer's Bluetooth LE service through Windows' own Bluetooth LE API: no driver of Razer's is needed, and
//! the mouse must be paired with Windows.
//!
//! One exchange at a time: the 8-byte header is written on its own, then the payload in writes of at most 20 bytes,
//! each with response; the answer is a header notification `[request id, length, 0 ×5, status]` and the payload in the
//! notifications after it, cut to the length. Notifications for another request id are ignored (PROTOCOL.md).

use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use windows::core::{Ref, GUID};
use windows::Devices::Bluetooth::BluetoothCacheMode;
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristic, GattClientCharacteristicConfigurationDescriptorValue, GattCommunicationStatus,
    GattDeviceService, GattValueChangedEventArgs, GattWriteOption,
};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter};

use super::{is_stages_write, receiver_args, stages_payload, translate, Answer, Request, STAGES_READ};
use crate::error::{Error, Result};
use crate::report::Report;
use crate::transport::Transport;

const SERVICE: GUID = GUID::from_u128(0x5240_1523_f97c_7f90_0e7f_6c6f_4e36_db1c);
const WRITE: GUID = GUID::from_u128(0x5240_1524_f97c_7f90_0e7f_6c6f_4e36_db1c);
const NOTIFY: GUID = GUID::from_u128(0x5240_1525_f97c_7f90_0e7f_6c6f_4e36_db1c);
/// The most one write carries.
const CHUNK: usize = 20;
/// How long an answer may take. The mouse answered within a few tens of milliseconds while awake.
const ANSWER_WITHIN: Duration = Duration::from_millis(1500);
/// What the receiver says for a mouse that does not answer; a link that cannot reach the mouse says the same.
const NO_ANSWER: u8 = 0x04;
const NOT_SUPPORTED: u8 = 0x05;
/// Opening the service again when Windows gives nothing (see `find`): every 200 ms, for a second. The gap lasts about
/// 10 seconds after a program lets the service go (measured); callers that can wait longer, such as the
/// command-line tool, try again themselves.
const OPEN_PAUSE: Duration = Duration::from_millis(200);
const OPEN_ATTEMPTS: u32 = 5;
/// The device mode write, refused here as well as by the write guard.
const MODE_WRITE: [u8; 4] = [0x01, 0x02, 0x00, 0x00];

fn io(what: &str, error: &windows::core::Error) -> Error {
    Error::Io(format!("{what}: {error}"))
}

/// The service of the mouse with these Bluetooth ids, if Windows knows one. Windows names the service's device
/// `…_Dev_VID&02<vendor>_PID&<product>_…`.
fn find(vendor_id: u16, product_id: u16) -> Result<Option<GattDeviceService>> {
    let selector = GattDeviceService::GetDeviceSelectorFromUuid(SERVICE).map_err(|e| io("selector", &e))?;
    let found = DeviceInformation::FindAllAsyncAqsFilter(&selector)
        .and_then(|op| op.join())
        .map_err(|e| io("looking for the Bluetooth service", &e))?;
    let wanted = format!("vid&02{vendor_id:04x}_pid&{product_id:04x}");
    for info in &found {
        let id = info.Id().map_err(|e| io("service id", &e))?;
        if id.to_string().to_lowercase().contains(&wanted) {
            // For about 10 seconds after another program lets the service go (the app quitting, then the command-line
            // tool starting), Windows opens it as nothing, an error whose code is 0: it is asked again for a while.
            let mut tries = 0;
            loop {
                match GattDeviceService::FromIdAsync(&id).and_then(|op| op.join()) {
                    Ok(service) => return Ok(Some(service)),
                    Err(error) if error.code().is_ok() && tries < OPEN_ATTEMPTS => {
                        tries += 1;
                        std::thread::sleep(OPEN_PAUSE);
                    }
                    Err(error) if error.code().is_ok() => {
                        return Err(Error::OpenFailed(
                            "Windows did not open the mouse's Bluetooth service: another program holds it, or let it go moments ago"
                                .into(),
                        ))
                    }
                    Err(error) => return Err(io("opening the Bluetooth service", &error)),
                }
            }
        }
    }
    Ok(None)
}

pub struct GattTransport {
    service: GattDeviceService,
    write: GattCharacteristic,
    notify: GattCharacteristic,
    token: i64,
    answers: Receiver<Vec<u8>>,
    request_id: u8,
}

impl GattTransport {
    /// Opens the mouse's service and switches its answers on; `None` when Windows knows no such mouse. Nothing is sent
    /// to the mouse but the switch.
    pub fn open(vendor_id: u16, product_id: u16) -> Result<Option<Self>> {
        let Some(service) = find(vendor_id, product_id)? else { return Ok(None) };
        let characteristic = |uuid: GUID| -> Result<GattCharacteristic> {
            let result = service
                .GetCharacteristicsForUuidWithCacheModeAsync(uuid, BluetoothCacheMode::Cached)
                .and_then(|op| op.join())
                .map_err(|e| io("characteristics", &e))?;
            if result.Status().map_err(|e| io("characteristics", &e))? != GattCommunicationStatus::Success {
                return Err(Error::Asleep);
            }
            result.Characteristics().and_then(|list| list.GetAt(0)).map_err(|e| io("characteristic", &e))
        };
        let write = characteristic(WRITE)?;
        let notify = characteristic(NOTIFY)?;
        let (sender, answers) = mpsc::channel();
        let handler = TypedEventHandler::new(move |_, args: Ref<GattValueChangedEventArgs>| {
            if let Some(args) = args.as_ref() {
                let buffer = args.CharacteristicValue()?;
                let mut bytes = vec![0u8; buffer.Length()? as usize];
                DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
                let _ = sender.send(bytes);
            }
            Ok(())
        });
        let token = notify.ValueChanged(&handler).map_err(|e| io("listening", &e))?;
        let transport = Self { service, write, notify, token, answers, request_id: 0x30 };
        let status = transport
            .notify
            .WriteClientCharacteristicConfigurationDescriptorAsync(
                GattClientCharacteristicConfigurationDescriptorValue::Notify,
            )
            .and_then(|op| op.join())
            .map_err(|e| io("switching answers on", &e))?;
        if status != GattCommunicationStatus::Success {
            // Paired but not connected: asleep, switched off, or on its receiver.
            return Err(Error::Asleep);
        }
        Ok(Some(transport))
    }

    /// Writes one value; `false` when the mouse cannot be reached.
    fn send(&self, bytes: &[u8]) -> Result<bool> {
        let writer = DataWriter::new().map_err(|e| io("writer", &e))?;
        writer.WriteBytes(bytes).map_err(|e| io("writer", &e))?;
        let buffer = writer.DetachBuffer().map_err(|e| io("writer", &e))?;
        let result = self
            .write
            .WriteValueWithResultAndOptionAsync(&buffer, GattWriteOption::WriteWithResponse)
            .and_then(|op| op.join())
            .map_err(|e| io("write", &e))?;
        match result.Status().map_err(|e| io("write", &e))? {
            GattCommunicationStatus::Success => Ok(true),
            GattCommunicationStatus::Unreachable => Ok(false),
            other => Err(Error::Io(format!("write: {other:?}"))),
        }
    }

    /// One exchange: the status the mouse gave and the payload, or `None` when it could not be reached or did not
    /// answer in time.
    fn exchange(&mut self, key: [u8; 4], payload: &[u8]) -> Result<Option<(u8, Vec<u8>)>> {
        let is_read = key[1] & 0x80 != 0;
        if key == MODE_WRITE || (is_read && !payload.is_empty()) {
            return Err(Error::Forbidden(format!("{key:02X?} on the Bluetooth channel")));
        }
        while self.answers.try_recv().is_ok() {}
        self.request_id = self.request_id.wrapping_add(1).max(0x30);
        let id = self.request_id;
        let length = u8::try_from(payload.len()).map_err(|_| Error::Internal("payload too long".into()))?;
        if !self.send(&[id, length, 0, 0, key[0], key[1], key[2], key[3]])? {
            return Ok(None);
        }
        for chunk in payload.chunks(CHUNK) {
            if !self.send(chunk)? {
                return Ok(None);
            }
        }
        let end = Instant::now() + ANSWER_WITHIN;
        let mut header: Option<(usize, u8)> = None;
        let mut data = Vec::new();
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            let Ok(frame) = self.answers.recv_timeout(left) else { break };
            match header {
                None if frame.len() >= 8 && frame[0] == id && matches!(frame[7], 0x02 | 0x03 | 0x05) => {
                    header = Some((usize::from(frame[1]), frame[7]));
                    if frame[7] != 0x02 || frame[1] == 0 {
                        break;
                    }
                }
                None => {}
                Some((length, _)) => {
                    data.extend_from_slice(&frame);
                    if data.len() >= length {
                        break;
                    }
                }
            }
        }
        let Some((length, status)) = header else { return Ok(None) };
        if status == 0x02 && data.len() < length {
            return Err(Error::Io(format!("{key:02X?}: {} of {length} bytes arrived", data.len())));
        }
        data.truncate(length);
        Ok(Some((status, data)))
    }
}

impl Transport for GattTransport {
    fn transfer(&mut self, request: &Report) -> Result<Report> {
        let (command, args) = (request.command(), request.args());
        let request_here: Option<Request> = if is_stages_write(command, args) {
            let read = match self.exchange(STAGES_READ, &[])? {
                Some((0x02, read)) => read,
                // Busy, or refused: nothing was written, and the answer says why, as the receiver's would.
                Some((status, _)) => return Ok(Report::answer_to(request, status, &[])),
                None => return Ok(Report::answer_to(request, NO_ANSWER, &[])),
            };
            let payload = stages_payload(args, &read)
                .ok_or_else(|| Error::Internal(format!("the stages read {read:02X?} is not the mouse's stages")))?;
            Some(Request { key: super::STAGES_WRITE, payload, answer: Answer::Nothing })
        } else {
            translate(command, args)
        };
        let Some(here) = request_here else {
            return Ok(Report::answer_to(request, NOT_SUPPORTED, &[]));
        };
        Ok(match self.exchange(here.key, &here.payload)? {
            None => Report::answer_to(request, NO_ANSWER, &[]),
            Some((status, payload)) => Report::answer_to(request, status, &receiver_args(here.answer, &payload)),
        })
    }
}

impl Drop for GattTransport {
    fn drop(&mut self) {
        let _ = self.notify.RemoveValueChanged(self.token);
        let _ = self.service.Close();
    }
}

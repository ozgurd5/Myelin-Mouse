// A general Bluetooth LE probe for the Basilisk V3 X HyperSpeed. Arguments: `r:KEY` reads (KEY is 8 hex digits, bit 7
// of its second byte set), `w:KEY:PAYLOAD` writes, `dis` reads the Device Information service. Waits up to 3 minutes
// for the mouse's service. Writes only what is given on the command line.
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::core::GUID;
use windows::Devices::Bluetooth::GenericAttributeProfile::*;
use windows::Devices::Enumeration::DeviceInformation;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::{DataReader, DataWriter};

const SERVICE: GUID = GUID::from_u128(0x52401523_f97c_7f90_0e7f_6c6f4e36db1c);
const WRITE: GUID = GUID::from_u128(0x52401524_f97c_7f90_0e7f_6c6f4e36db1c);
const NOTIFY: GUID = GUID::from_u128(0x52401525_f97c_7f90_0e7f_6c6f4e36db1c);
const DIS: GUID = GUID::from_u128(0x0000180a_0000_1000_8000_00805f9b34fb);
const WANTED: &str = "vid&02068e_pid&00ba";
/// Set while watching, so a sleeping mouse does not fill the log.
static QUIET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct Channel {
    write: GattCharacteristic,
    rx: mpsc::Receiver<Vec<u8>>,
    req: u8,
}

impl Channel {
    fn send(&self, bytes: &[u8]) {
        let w = DataWriter::new().unwrap();
        w.WriteBytes(bytes).unwrap();
        match self.write.WriteValueWithResultAndOptionAsync(&w.DetachBuffer().unwrap(), GattWriteOption::WriteWithResponse).and_then(|op| op.join()) {
            Ok(r) => {
                let st = r.Status().unwrap();
                if st != GattCommunicationStatus::Success && !QUIET.load(std::sync::atomic::Ordering::Relaxed) { println!("GATT write: {st:?}"); }
            }
            Err(e) => if !QUIET.load(std::sync::atomic::Ordering::Relaxed) { println!("GATT write failed: {e}") },
        }
    }

    /// One exchange: returns (status, payload).
    fn exchange(&mut self, key: [u8; 4], payload: &[u8]) -> (u8, Vec<u8>) {
        while self.rx.try_recv().is_ok() {}
        self.req = self.req.wrapping_add(1);
        let req = self.req;
        self.send(&[req, payload.len() as u8, 0, 0, key[0], key[1], key[2], key[3]]);
        for chunk in payload.chunks(20) {
            self.send(chunk);
        }
        let end = Instant::now() + Duration::from_millis(2000);
        let mut header: Option<(usize, u8)> = None;
        let mut data = Vec::new();
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            let Ok(frame) = self.rx.recv_timeout(left) else { break };
            match header {
                None if frame.len() >= 8 && frame[0] == req && matches!(frame[7], 2 | 3 | 5) => {
                    header = Some((frame[1] as usize, frame[7]));
                    if frame[7] != 2 || frame[1] == 0 { break; }
                }
                None => {}
                Some((len, _)) => {
                    data.extend_from_slice(&frame);
                    if data.len() >= len { break; }
                }
            }
        }
        let Some((len, status)) = header else { return (0xFF, Vec::new()) };
        data.truncate(len);
        (status, data)
    }

    fn read(&mut self, key: [u8; 4]) -> Vec<u8> {
        let (status, data) = self.exchange(key, &[]);
        assert_eq!(status, 2, "read {key:02X?} answered status {status:02X}");
        data
    }
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn find(uuid: GUID) -> Option<GattDeviceService> {
    let selector = GattDeviceService::GetDeviceSelectorFromUuid(uuid).ok()?;
    let found = DeviceInformation::FindAllAsyncAqsFilter(&selector).ok()?.join().ok()?;
    for info in &found {
        let id = info.Id().ok()?;
        if id.to_string().to_lowercase().contains(WANTED) {
            return GattDeviceService::FromIdAsync(&id).ok()?.join().ok();
        }
    }
    None
}

fn dis() {
    let Some(service) = find(DIS) else { println!("dis: no Device Information service"); return };
    let chars = service.GetCharacteristicsAsync().unwrap().join().unwrap();
    println!("dis: status {:?}", chars.Status().unwrap());
    for c in &chars.Characteristics().unwrap() {
        let uuid = c.Uuid().unwrap();
        match c.ReadValueAsync().and_then(|op| op.join()) {
            Ok(r) if r.Status().unwrap() == GattCommunicationStatus::Success => {
                let buffer = r.Value().unwrap();
                let mut bytes = vec![0u8; buffer.Length().unwrap() as usize];
                DataReader::FromBuffer(&buffer).unwrap().ReadBytes(&mut bytes).unwrap();
                println!("dis {:08x}: {:02X?} {:?}", uuid.data1, bytes, String::from_utf8_lossy(&bytes));
            }
            Ok(r) => println!("dis {:08x}: {:?}", uuid.data1, r.Status().unwrap()),
            Err(e) => println!("dis {:08x}: {e}", uuid.data1),
        }
    }
}

fn main() -> windows::core::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let started = Instant::now();
    let service = loop {
        if let Some(s) = find(SERVICE) {
            // Connected only when the mouse takes the notification switch; the characteristics come from the cache.
            let ok = s.GetCharacteristicsForUuidAsync(NOTIFY).ok().and_then(|op| op.join().ok())
                .and_then(|r| r.Characteristics().ok()).and_then(|l| l.GetAt(0).ok())
                .and_then(|n| n.WriteClientCharacteristicConfigurationDescriptorAsync(GattClientCharacteristicConfigurationDescriptorValue::Notify).ok())
                .and_then(|op| op.join().ok()) == Some(GattCommunicationStatus::Success);
            if ok { break s; }
        }
        if started.elapsed() > Duration::from_secs(180) { println!("no mouse on Bluetooth after 3 minutes"); std::process::exit(2); }
        std::thread::sleep(Duration::from_secs(2));
    };
    println!("service open after {:.1}s", started.elapsed().as_secs_f32());
    let ch = |uuid| service.GetCharacteristicsForUuidAsync(uuid).unwrap().join().unwrap().Characteristics().unwrap().GetAt(0);
    let write = ch(WRITE)?;
    let notify = ch(NOTIFY)?;
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let token = notify.ValueChanged(&TypedEventHandler::new(move |_, args: windows::core::Ref<GattValueChangedEventArgs>| {
        if let Some(args) = args.as_ref() {
            let buffer = args.CharacteristicValue()?;
            let mut bytes = vec![0u8; buffer.Length()? as usize];
            DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
            let _ = tx.send(bytes);
        }
        Ok(())
    }))?;
    let st = notify.WriteClientCharacteristicConfigurationDescriptorAsync(GattClientCharacteristicConfigurationDescriptorValue::Notify)?.join()?;
    println!("notify: {st:?}");
    std::thread::sleep(Duration::from_millis(300));
    let mut c = Channel { write, rx, req: 0x4F };
    for arg in &args {
        if arg == "dis" { dis(); continue; }
        if let Some(rest) = arg.strip_prefix("hammer:") {
            // Writes KEY:PAYLOAD again and again, 300 ms apart, until the mouse stops answering (it fell asleep with
            // writes in flight); prints how many were answered and when it stopped.
            let parts: Vec<&str> = rest.split(':').collect();
            let key: [u8; 4] = hex(parts[0]).try_into().unwrap();
            assert!(key[1] & 0x80 == 0 && key != [1, 2, 0, 0], "{arg} refused");
            let payload = hex(parts[1]);
            QUIET.store(true, std::sync::atomic::Ordering::Relaxed);
            let mut answered = 0u32;
            loop {
                let (status, _) = c.exchange(key, &payload);
                let epoch = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
                if status != 0x02 {
                    println!("{epoch} hammer: {answered} writes answered, then status {status:02X}: the mouse is asleep");
                    break;
                }
                answered += 1;
                if answered % 50 == 0 { println!("{epoch} hammer: {answered} writes answered"); }
                std::thread::sleep(Duration::from_millis(300));
            }
            continue;
        }
        if let Some(secs) = arg.strip_prefix("watch:") {
            // The battery every second for `secs` seconds, with the time; a read with no answer is the mouse asleep.
            let end = Instant::now() + Duration::from_secs(secs.parse().unwrap());
            QUIET.store(true, std::sync::atomic::Ordering::Relaxed);
            let mut last = String::new();
            let mut last_at = Instant::now();
            while Instant::now() < end {
                let (status, data) = c.exchange([0x05, 0x81, 0x00, 0x01], &[]);
                let now = format!("status {status:02X} {data:02X?}");
                let epoch = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
                if status == 0xFF {
                    // No answer: the mouse is asleep. The caller opens the service anew once it is back.
                    println!("{epoch} battery: no answer, the mouse is asleep");
                    std::process::exit(3);
                }
                if now != last || last_at.elapsed() > Duration::from_secs(30) {
                    println!("{epoch} battery {now}");
                    last = now;
                    last_at = Instant::now();
                }
                std::thread::sleep(Duration::from_millis(1000));
            }
            continue;
        }
        let parts: Vec<&str> = arg.split(':').collect();
        let key: [u8; 4] = hex(parts[1]).try_into().unwrap();
        match parts[0] {
            "r" => {
                assert!(key[1] & 0x80 != 0, "{arg} is not a read");
                let (status, data) = c.exchange(key, &[]);
                println!("r {}: status {status:02X} len {} [{}]", parts[1], data.len(), data.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "));
            }
            "w" => {
                assert!(key[1] & 0x80 == 0 && key != [1, 2, 0, 0], "{arg} refused");
                let payload = hex(parts.get(2).copied().unwrap_or(""));
                let (status, data) = c.exchange(key, &payload);
                println!("w {} {:02X?}: status {status:02X} {data:02X?}", parts[1], payload);
            }
            _ => panic!("{arg}?"),
        }
    }
    let _ = notify.RemoveValueChanged(token);
    let _ = service.Close();
    Ok(())
}

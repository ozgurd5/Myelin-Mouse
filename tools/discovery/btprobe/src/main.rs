// Read-only probe of PRODUCT.md fact 4: lists the mouse's Bluetooth HID interfaces and sends each one two reads
// (firmware, battery). Nothing else is sent.
use myelin_core::command::Command;
use myelin_core::features::identity;
use myelin_core::transport::{self, Exchange, HidTransport, Link};

fn main() {
    let api = hidapi::HidApi::new().unwrap();
    for d in api.device_list().filter(|d| d.vendor_id() == 0x068E || d.vendor_id() == 0x1532) {
        println!("{:04X}:{:04X} if={} page={:04X} usage={:04X} {}", d.vendor_id(), d.product_id(), d.interface_number(), d.usage_page(), d.usage(), d.path().to_string_lossy());
    }
    drop(api);
    let battery = Command::new(0x07, 0x80, 0x02);
    for c in transport::candidates(0x068E).unwrap() {
        print!("probe {:04X} if={} : ", c.product_id, c.interface);
        match HidTransport::open(&c) {
            Err(e) => println!("open failed: {e}"),
            Ok(hid) => {
                let mut link = Link::new(Box::new(hid), 0x1F);
                for (name, cmd) in [("firmware", identity::FIRMWARE), ("battery", battery)] {
                    assert!(cmd.is_read());
                    match link.exchange(cmd, &[]) {
                        Ok(r) => print!("{name} ok {:02X?} ", &r.bytes()[..12]),
                        Err(e) => print!("{name} err {e} "),
                    }
                }
                println!();
            }
        }
    }
}

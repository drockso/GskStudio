#[allow(dead_code)]
#[path = "../src/i18n.rs"]
mod i18n;
#[path = "../src/device.rs"]
mod device;
#[path = "../src/gskrm.rs"]
pub mod gskrm;
const USAGE: &str = "gskrm_read (--check-access|--read-probe) <IPv4 стойки>";
fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("GSKRM — {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(flag), Some(ip), None) = (args.next(), args.next(), args.next()) else {
        return Err(USAGE.into());
    };
    if flag == "--check-access" {
        println!("Права GSKRM: {}", gskrm::check_access(ip.parse()?)?);
        return Ok(());
    }
    if flag != "--read-probe" {
        return Err(USAGE.into());
    }
    let mut reader = gskrm::Reader::connect(ip.parse()?)?;
    println!("CNC: {}", reader.model);
    for n in [500, 501, 502, 508] {
        std::thread::sleep(std::time::Duration::from_millis(150));
        match reader.common(n).map_err(|e| format!("#{n}: {e}"))? {
            Some(v) => println!("#{n} = {v}"),
            None => println!("#{n} = <пусто>"),
        }
    }
    Ok(())
}

use desperado::IqFormat;
use rs162::{decode::mmsi::MmsiInfo, dsp::ais::AIS_SAMPLE_RATE_96K, sources::AisIqSource};
use serde_json::json;
use std::env;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();

    let filename = if args.len() == 1 {
        "crates/rs162/data/ais_96k.bin"
    } else if args.len() == 2 {
        &args[1]
    } else {
        eprintln!("Usage: {} [iq_file]", args[0]);
        eprintln!("If no file is specified, uses data/ais_96k.bin");
        std::process::exit(1);
    };

    let mut source = AisIqSource::from_file(filename, AIS_SAMPLE_RATE_96K, IqFormat::Cu8)?;
    let mut last_stats = 0.0;
    while let Some(result) = source.next() {
        if let Some(stats) = source.stats().filter(|s| s.timestamp > last_stats) {
            last_stats = stats.timestamp;
            eprintln!("{}", serde_json::to_string(stats)?);
        }
        match result {
            Ok(msg) => {
                if let Some(ais_msg) = msg.decode() {
                    let output = json!({
                        "signal_level": msg.signal_level,
                        "snr": msg.snr,
                        "frequency_offset": msg.frequency_offset,
                        "timestamp": msg.timestamp,
                        "channel": msg.channel,
                        "message": ais_msg,
                        "mmsi_info": MmsiInfo::from_message(&ais_msg).ok()
                    });
                    println!("{}", serde_json::to_string(&output)?);
                }
            }
            Err(e) => eprintln!("Read error: {}", e),
        }
    }

    Ok(())
}

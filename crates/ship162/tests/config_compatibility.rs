use std::process::Command;

fn help_with_config(config: &str) -> std::process::Output {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("config.toml");
    std::fs::write(&path, config).unwrap();
    // --help parses the config but exits before Redis, MQTT, TCP or USB startup.
    Command::new(env!("CARGO_BIN_EXE_ship162"))
        .arg("--help")
        .env("SHIP162_CONFIG", path)
        .env("XDG_CONFIG_HOME", directory.path())
        .output()
        .unwrap()
}

#[test]
fn tcp_and_websocket_config_loads_in_every_build() {
    let output = help_with_config(
        r#"
        [[sources]]
        tcp = "127.0.0.1:5631"
        [[sources]]
        ws = "ws://127.0.0.1:9876/45678"
    "#,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(all(feature = "mqtt", feature = "rtlsdr"))]
#[test]
fn mixed_network_and_nested_rtl_config_loads_without_starting_sources() {
    let output = help_with_config(
        r#"
        redis_url = "redis://localhost:6379"
        interactive = true
        prevent_sleep = true
        [[sources]]
        tcp = "127.0.0.1:5631"
        [[sources]]
        mqtt = "mqtt://mqtt.digitraffic.fi"
        [[sources]]
        ws = "ws://127.0.0.1:9876/45678"
        [[sources]]
        rtlsdr = { device = 0, sample_rate = 2304000 }
    "#,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("Usage: ship162"));
}

#[cfg(feature = "soapy")]
#[test]
fn structured_soapy_args_and_rate_load_with_soapy_enabled() {
    let output = help_with_config(
        r#"
        [[sources]]
        soapy = { args = "driver=airspy", sample_rate = 3000000 }
        gain = { LNA = 13, MIX = 3, VGA = 13 }
    "#,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(not(feature = "mqtt"))]
#[test]
fn mixed_config_with_disabled_mqtt_explains_missing_feature() {
    let output = help_with_config(
        r#"
        [[sources]]
        tcp = "127.0.0.1:5631"
        [[sources]]
        mqtt = "mqtt://mqtt.digitraffic.fi"
        [[sources]]
        ws = "ws://127.0.0.1:9876/45678"
    "#,
    );
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("MQTT support is not enabled"), "{error}");
    assert!(error.contains("--features mqtt"), "{error}");
    assert!(!error.contains("untagged enum"), "{error}");
}

// Invalid files tell which one was read, without starting anything.
#[cfg(unix)]
#[test]
fn config_files_are_searched_in_the_documented_order() {
    let home = tempfile::tempdir().unwrap();
    let write = |directory: &str, content: &str| {
        let directory = home.path().join(directory).join("ship162");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("config.toml"), content).unwrap();
    };
    let run = |variables: &[(&str, &str)]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ship162"));
        command
            .arg("--help")
            .current_dir(home.path())
            .env_remove("SHIP162_CONFIG")
            .env_remove("XDG_CONFIG_HOME")
            .env("HOME", home.path());
        for (name, directory) in variables {
            command.env(name, home.path().join(directory));
        }
        let output = command.output().unwrap();
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    assert!(run(&[]).0, "no configuration file is not an error");

    let default = if cfg!(target_os = "macos") {
        "Library/Application Support"
    } else {
        ".config"
    };
    write(default, "invalid");
    assert!(run(&[])
        .1
        .contains(&format!("{default}/ship162/config.toml")));

    write("xdg", "invalid");
    let xdg = ("XDG_CONFIG_HOME", "xdg");
    assert!(run(&[xdg]).1.contains("xdg/ship162/config.toml"));

    // An explicit file is the only one read
    std::fs::write(home.path().join("valid.toml"), "").unwrap();
    let (success, error) = run(&[xdg, ("SHIP162_CONFIG", "valid.toml")]);
    assert!(success, "{error}");
}

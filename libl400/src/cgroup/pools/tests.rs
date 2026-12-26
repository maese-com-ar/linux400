use super::*;

fn attributes() -> Attributes<'static> {
    Attributes {
        cpu_weight: "250\n",
        cpu_max: "50000 100000\n",
        io_weight: "default 37\n",
        memory_high: "67108864\n",
        memory_max: "134217728\n",
        pids_max: "32\n",
    }
}
fn policy() -> PoolPolicy {
    PoolPolicy {
        limits: Limits {
            cpu_quota_us: 50000,
            cpu_period_us: 100000,
            memory_max_bytes: 134217728,
            pids_max: 32,
        },
        cpu_weight: 250,
        io_weight: 37,
        memory_high_bytes: 67108864,
    }
}
fn from_params(params: &CgroupParams) -> PoolReadback {
    PoolReadback::decode(Attributes {
        cpu_weight: &params.cpu_weight.to_string(),
        cpu_max: &params.cpu_max,
        io_weight: &format!("default {}\n", params.io_weight),
        memory_high: &params.memory_high,
        memory_max: &params.memory_max,
        pids_max: &params.pids_max.to_string(),
    })
    .unwrap()
}

#[test]
fn documented_default_io_weight_is_preserved_instead_of_replaced_with_100() {
    for weight in [1, 37, 50, 100, 10000] {
        let raw = format!("default {weight}\n");
        let decoded = PoolReadback::decode(Attributes {
            io_weight: &raw,
            ..attributes()
        })
        .unwrap();
        assert_eq!(decoded.io_default_weight, weight);
        assert_eq!(decoded.legacy_params().unwrap().io_weight, weight);
        assert_eq!(decoded.cpu_weight, 250);
        assert_eq!(decoded.legacy_params().unwrap().pids_max, 32);
    }
}

#[test]
fn existing_default_interactive_and_batch_profiles_roundtrip_bounded_contract() {
    for params in [
        CgroupParams::default(),
        CgroupParams::interactive(),
        CgroupParams::batch(),
    ] {
        let policy = PoolPolicy::try_from(&params).unwrap();
        let rebuilt = policy.params().unwrap();
        let observed = from_params(&rebuilt);
        assert!(policy.matches_readback(&observed));
        let legacy = observed.legacy_params().unwrap();
        assert_eq!(PoolPolicy::try_from(&legacy).unwrap(), policy);
        assert_eq!(rebuilt.memory_high, params.memory_high);
        assert_eq!(rebuilt.memory_max, params.memory_max);
        assert_eq!(rebuilt.cpu_max, params.cpu_max);
        assert_eq!(rebuilt.cpu_weight, params.cpu_weight);
        assert_eq!(rebuilt.io_weight, params.io_weight);
        assert_eq!(rebuilt.pids_max, params.pids_max);
    }
}

#[test]
fn io_device_overrides_are_retained_and_never_silently_lost_in_legacy_conversion() {
    let read = PoolReadback::decode(Attributes {
        io_weight: "default 37\n8:16 200\n8:0 50\n",
        ..attributes()
    })
    .unwrap();
    assert_eq!(
        read.io_device_weights,
        BTreeMap::from([((8, 16), 200), ((8, 0), 50)])
    );
    assert!(
        read.legacy_params()
            .unwrap_err()
            .to_string()
            .contains("overrides")
    );
    assert!(!policy().matches_readback(&read));
    for io in [
        "37",
        "",
        "default 37\ndefault 50",
        "default 37\n8:0 50\n8:0 100",
        "default 37\n8:0 default",
        "default 37\n8:-1 20",
        "default 37\n4294967296:0 20",
        "default 37\n8:0 0",
        "default 37\n8:0 10001",
    ] {
        assert!(
            PoolReadback::decode(Attributes {
                io_weight: io,
                ..attributes()
            })
            .is_err(),
            "{io}"
        );
    }
}

#[test]
fn unlimited_and_idle_observations_are_explicit_not_converted_into_finite_defaults() {
    let read = PoolReadback::decode(Attributes {
        cpu_weight: "0",
        cpu_max: "max 100000",
        memory_high: "max",
        memory_max: "max",
        pids_max: "max",
        ..attributes()
    })
    .unwrap();
    assert_eq!(read.cpu_weight, 0);
    assert_eq!(read.cpu_max.quota, Ceiling::Max);
    assert_eq!(read.memory_max, Ceiling::Max);
    assert_eq!(read.pids_max, Ceiling::Max);
    assert!(
        read.legacy_params()
            .unwrap_err()
            .to_string()
            .contains("unlimited pids.max")
    );
    assert!(!policy().matches_readback(&read));
    let supported = PoolReadback::decode(Attributes {
        cpu_max: "max 100000",
        memory_high: "max",
        memory_max: "max",
        ..attributes()
    })
    .unwrap();
    let legacy = supported.legacy_params().unwrap();
    assert_eq!(legacy.cpu_max, "max 100000");
    assert_eq!(legacy.memory_max, "max");
    assert!(PoolPolicy::try_from(&legacy).is_err());
    let zero_tasks = PoolReadback::decode(Attributes {
        pids_max: "0",
        ..attributes()
    })
    .unwrap();
    assert_eq!(zero_tasks.pids_max, Ceiling::Value(0));
    assert!(PoolPolicy::try_from(&zero_tasks.legacy_params().unwrap()).is_err());
}

#[test]
fn malformed_overflow_noncanonical_or_missing_fields_never_yield_default_parameters() {
    for invalid in [
        "",
        "x",
        "-1",
        "+1",
        "01",
        " 1",
        "1 ",
        "1\n\n",
        "1\0",
        "18446744073709551616",
    ] {
        for index in 0..5 {
            let mut a = attributes();
            match index {
                0 => a.cpu_weight = invalid,
                1 => a.io_weight = invalid,
                2 => a.memory_high = invalid,
                3 => a.memory_max = invalid,
                _ => a.pids_max = invalid,
            }
            assert!(PoolReadback::decode(a).is_err(), "field{index} {invalid:?}");
        }
    }
    for invalid in [
        "",
        "max",
        "0 100000",
        "1000 0",
        "1000  100000",
        "1000 100000 extra",
        "1000\t100000",
        "-1 100000",
        "max 0100000",
        "max 100000\n\n",
    ] {
        assert!(
            PoolReadback::decode(Attributes {
                cpu_max: invalid,
                ..attributes()
            })
            .is_err(),
            "{invalid:?}"
        );
    }
    let huge = "1".repeat(4097);
    assert!(
        PoolReadback::decode(Attributes {
            memory_max: &huge,
            ..attributes()
        })
        .is_err()
    );
}

#[test]
fn exact_match_checks_every_setting_including_soft_memory_limit_and_overrides() {
    let policy = policy();
    let original = PoolReadback::decode(attributes()).unwrap();
    assert!(policy.matches_readback(&original));
    for index in 0..8 {
        let mut changed = original.clone();
        match index {
            0 => changed.cpu_weight += 1,
            1 => changed.cpu_max.quota = Ceiling::Max,
            2 => changed.cpu_max.period_us += 1,
            3 => changed.io_default_weight += 1,
            4 => {
                changed.io_device_weights.insert((8, 0), 37);
            }
            5 => changed.memory_high = Ceiling::Value(1),
            6 => changed.memory_max = Ceiling::Max,
            _ => changed.pids_max = Ceiling::Max,
        }
        assert!(!policy.matches_readback(&changed), "field{index}");
    }
}

#[test]
fn provisioning_bounds_reuse_limits_and_reject_invalid_memory_order_before_parameters() {
    for index in 0..9 {
        let mut bad = policy();
        match index {
            0 => bad.cpu_weight = 0,
            1 => bad.io_weight = 10001,
            2 => bad.memory_high_bytes = 0,
            3 => bad.memory_high_bytes = bad.limits.memory_max_bytes + 1,
            4 => bad.limits.cpu_period_us = 1,
            5 => bad.limits.cpu_quota_us = 999,
            6 => bad.limits.memory_max_bytes = MIN_MEMORY_MAX_BYTES - 1,
            7 => bad.limits.memory_max_bytes = MAX_MEMORY_MAX_BYTES + 1,
            _ => bad.limits.pids_max = 1,
        }
        assert!(bad.validate().is_err());
        assert!(bad.params().is_err());
        assert!(!bad.matches_readback(&PoolReadback::decode(attributes()).unwrap()));
    }
    let mut edge = policy();
    edge.memory_high_bytes = edge.limits.memory_max_bytes;
    assert!(edge.validate().is_ok());
    // Externally observed order is retained, not rewritten into a desired policy.
    let observed = PoolReadback::decode(Attributes {
        memory_high: "268435456",
        ..attributes()
    })
    .unwrap();
    assert_eq!(observed.memory_high, Ceiling::Value(268435456));
    assert!(PoolPolicy::try_from(&observed.legacy_params().unwrap()).is_err());
}

#[test]
fn ordinary_file_fixture_uses_real_bounded_reader_and_decoder_without_host_access() {
    let root = tempfile::tempdir().unwrap();
    let values = [
        ("cpu.weight", "250\n"),
        ("cpu.max", "50000 100000\n"),
        ("io.weight", "default 37\n"),
        ("memory.high", "67108864\n"),
        ("memory.max", "134217728\n"),
        ("pids.max", "32\n"),
    ];
    for (name, value) in values {
        std::fs::write(root.path().join(name), value).unwrap();
    }
    let read = |name| super::super::read_cgroup_param(root.path(), name).unwrap();
    let cpu_weight = read("cpu.weight");
    let cpu_max = read("cpu.max");
    let io_weight = read("io.weight");
    let memory_high = read("memory.high");
    let memory_max = read("memory.max");
    let pids_max = read("pids.max");
    let decoded = PoolReadback::decode(Attributes {
        cpu_weight: &cpu_weight,
        cpu_max: &cpu_max,
        io_weight: &io_weight,
        memory_high: &memory_high,
        memory_max: &memory_max,
        pids_max: &pids_max,
    })
    .unwrap();
    assert!(policy().matches_readback(&decoded));
    assert_eq!(decoded.legacy_params().unwrap().io_weight, 37);
    for (name, value) in values {
        assert_eq!(
            std::fs::read_to_string(root.path().join(name)).unwrap(),
            value
        );
    }
    // This regular filesystem fixture demonstrates parsing only, not cgroup2.
    assert!(super::super::limits::inspect(root.path()).is_err());
}

#[test]
fn failed_missing_oversized_or_non_utf8_attribute_reads_stay_errors_and_preserve_bytes() {
    let root = tempfile::tempdir().unwrap();
    assert!(super::super::read_cgroup_param(root.path(), "pids.max").is_err());
    let path = root.path().join("cpu.weight");
    for data in [vec![b'1'; 4097], vec![0xff]] {
        std::fs::write(&path, &data).unwrap();
        assert!(super::super::read_cgroup_param(root.path(), "cpu.weight").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), data);
    }
    let mut invalid = PoolReadback::decode(attributes()).unwrap();
    invalid.io_default_weight = 0;
    assert!(invalid.legacy_params().is_err());
}

//! C ABI boundary: Rust values never cross out of the owned managed image.
use super::*;
fn kind(k: l400_rpg_frontend::native::Kind) -> String {
    use l400_rpg_frontend::native::Kind;
    match k {
        Kind::Character(n) => format!("Kind::Character({n})"),
        Kind::Packed(p, s) => format!("Kind::Packed({p},{s})"),
        Kind::Indicator => "Kind::Indicator".into(),
        Kind::Integer16 => "Kind::Integer16".into(),
    }
}
pub(super) fn emit(m: &Manifest, binding: &super::super::RpgBindings) -> io::Result<String> {
    use l400_rpg_frontend::native::service::Passing;
    let signatures = binding.signatures(&m.descriptor)?;
    let mut expected = String::from("fn expected()->Vec<Signature>{vec![");
    for s in &signatures {
        write!(
            expected,
            "Signature{{name:{:?}.into(),parameters:vec![",
            s.name
        )
        .unwrap();
        for p in &s.parameters {
            let passing = match p.passing {
                Passing::Value => "Value",
                Passing::Const => "Const",
                Passing::Reference => "Reference",
            };
            write!(
                expected,
                "Parameter{{name:{:?}.into(),kind:{},passing:Passing::{passing}}},",
                p.name,
                kind(p.kind)
            )
            .unwrap();
        }
        write!(
            expected,
            "],result:{}}},",
            s.result
                .map_or("None".into(), |k| format!("Some({})", kind(k)))
        )
        .unwrap();
    }
    expected.push_str("]}");
    let bytes = m.bytes()?;
    let metadata = format!(
        "#[used] #[unsafe(link_section=\".l400.service\")] static METADATA:[u8;{}]={:?};",
        bytes.len(),
        bytes
    );
    let contracts = m
        .descriptor
        .exports
        .iter()
        .map(|e| {
            e.signature()
                .map(|s| format!("&{:?}", s.into_bytes()))
                .map_err(invalid)
        })
        .collect::<io::Result<Vec<_>>>()?
        .join(",");
    let mut exports = String::new();
    for i in 0..m.descriptor.exports.len() {
        writeln!(exports,"#[unsafe(no_mangle)] pub unsafe extern \"C\" fn l400_image_export_{i}(state:*mut c_void,call:*const Call)->u32{{unsafe{{dispatch({i},state,call)}}}}").unwrap();
    }
    Ok(include_str!("rpg_bridge_template.inc")
        .replace(
            "__FACTORY_CREATE__",
            &format!("{}_create", binding.native_prefix),
        )
        .replace(
            "__FACTORY_SIGNATURES__",
            &format!("{}_signatures", binding.native_prefix),
        )
        .replace("__METADATA__", &metadata)
        .replace("__EXPECTED__", &expected)
        .replace("__CONTRACTS__", &contracts)
        .replace("__STEPS__", &binding.steps.to_string())
        .replace("__DEPTH__", &binding.call_depth.to_string())
        .replace("__EXPORTS__", &exports))
}

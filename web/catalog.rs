// Compiled from the catalog's source directory by build.py.
mod cmd;

fn row(fields: &[&str]) {
    assert!(fields.iter().all(|s| !s.contains(['\t', '\r', '\n'])));
    println!("{}", fields.join("\t"));
}

fn main() {
    println!("{}", cmd::COMMAND_METADATA_SCHEMA_VERSION);
    for base in cmd::COMMAND_METADATA {
        let c = cmd::runtime_command_metadata(base.name).unwrap();
        row(&["C", c.name, c.text, c.authority, c.linux400_level()]);
        for p in c.parameters {
            row(&[
                "P",
                p.name,
                p.type_,
                if p.required { "Yes" } else { "No" },
                p.values,
                p.default,
            ]);
        }
        for example in cmd::runtime_command_examples(c.name) {
            row(&["E", example]);
        }
    }
}

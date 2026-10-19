//! Test-only cold sled holder/allocator in an explicitly marked private fixture.
use std::{
    io::{self, Write},
    path::PathBuf,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(args.next().ok_or("fixture root")?);
    let queue = args.next().ok_or("queue")?;
    let mode = args.next().ok_or("mode")?;
    let (library, name) = queue.split_once('/').ok_or("qualified queue")?;
    l400::object::validate_object_name(library)?;
    l400::object::validate_object_name(name)?;
    if std::fs::read(root.join(".synthetic-dtaq-fixture"))? != b"linux400-test-only" {
        return Err("marked private fixture required".into());
    }
    let db = sled::open(root.join(queue))?;
    match mode.as_str() {
        "seed" => {
            let mut last = 0;
            for _ in 0..10000 {
                last = db.generate_id()?;
            }
            db.flush()?;
            println!("SEEDED={last}");
        }
        "hold" => {
            println!("READY");
            io::stdout().flush()?;
            let mut line = String::new();
            io::stdin().read_line(&mut line)?;
        }
        _ => return Err("seed or hold required".into()),
    }
    Ok(())
}

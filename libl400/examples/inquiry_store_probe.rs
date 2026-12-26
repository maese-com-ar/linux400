//! Native cross-process durability/lease probe; actors are trusted fixtures.
//! This does not certify authenticated service routing or a resumed application.
use l400::messaging::{Actor, Store};
use std::path::Path;
fn actor(uid: u32, job: &str) -> Actor {
    Actor {
        uid,
        profile: format!("USER{uid}"),
        job: job.into(),
    }
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let path = Path::new(args.get(2).expect("store directory"));
    match args[1].as_str() {
        "seed" => {
            let mut store = Store::open(path).unwrap();
            let message = store
                .send(
                    "queue-A",
                    actor(1001, "seed-job"),
                    "request-A",
                    "¿Continuar?",
                )
                .unwrap();
            assert_eq!(message.number, 1);
            assert!(message.reply.is_none());
            println!("seeded");
        }
        "reply" => {
            let mut store = Store::open(path).unwrap();
            let message = store
                .answer(1, actor(1002, "operator-job"), "reply-A", "Sí")
                .unwrap();
            assert_eq!(message.reply.unwrap().text, "Sí");
            println!("answered");
        }
        "read" => {
            let mut store = Store::open(path).unwrap();
            let message = store
                .send(
                    "queue-A",
                    actor(1001, "new-job"),
                    "request-A",
                    "¿Continuar?",
                )
                .unwrap();
            assert_eq!(message.number, 1);
            assert_eq!(message.sender.job, "seed-job");
            assert_eq!(message.reply.unwrap().text, "Sí");
            assert!(
                store
                    .answer(1, actor(1002, "new-operator"), "conflicting-reply", "No")
                    .is_err()
            );
            assert_eq!(store.queue("queue-A").unwrap().len(), 1);
            println!("recovered without resend or reply overwrite");
        }
        "lease" => {
            let _store = Store::open(path).unwrap();
            let child = std::process::Command::new(&args[0])
                .args(["contend", args[2].as_str()])
                .status()
                .unwrap();
            assert!(child.success());
            println!("exclusive owner verified across processes");
        }
        "contend" => {
            assert!(Store::open(path).is_err());
        }
        _ => panic!("unknown probe mode"),
    }
}

//! Private line-framed pipe for scripts/dev/tn5250_local.py.
fn main() -> anyhow::Result<()> {
    os400_tui::app::block::run()
}

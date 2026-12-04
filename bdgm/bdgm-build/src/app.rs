use bdgm::disc::{Entry, hadris::HadrisImageWriter};
use clap::Parser;

use crate::args::Args;

pub(crate) fn run() -> anyhow::Result<()> {
    let args = Args::parse();
    let entry = Entry::scan_dir(args.source)?;
    entry.write_udf(HadrisImageWriter::new(), args.output, args.dvd)
}

use bdgm::disc::{Entry, mkiso::MkisoImageWriter};
use clap::Parser;

use crate::args::Args;

pub(crate) fn run() -> anyhow::Result<()> {
    let args = Args::parse();
    let entry = Entry::scan_dir(args.source)?;
    entry.write_udf(MkisoImageWriter::new(), args.output, args.dvd)
}

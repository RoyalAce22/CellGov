//! The title selection of `dev spu-census` and `dev ppu-census`.

/// Which titles `cellgov dev spu-census` and `cellgov dev ppu-census`
/// read.
#[derive(Debug, clap::Args)]
#[group(required = true, multiple = false)]
pub(crate) struct TitleCensusScope {
    /// Every title in the registry.
    #[arg(long)]
    pub all: bool,
    /// One title, by short name.
    #[arg(long, value_name = "NAME")]
    pub title: Option<String>,
}

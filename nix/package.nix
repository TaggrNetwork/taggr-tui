{
  lib,
  rustPlatform,
  pkg-config,
  aws-lc,
  # one workspace crate: taggr-tui or taggr-cli
  pname ? "taggr-tui",
  description ? "Terminal client for Taggr, the decentralised social network",
}:

rustPlatform.buildRustPackage {
  inherit pname;
  version = (lib.importTOML ../crates/${pname}/Cargo.toml).package.version;

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../crates
    ];
  };

  cargoLock.lockFile = ../Cargo.lock;
  cargoBuildFlags = [
    "-p"
    pname
  ];
  cargoTestFlags = [
    "-p"
    pname
  ];

  # rustls (ic-agent, reqwest) links against AWS-LC
  nativeBuildInputs = [ pkg-config ];
  buildInputs = [ aws-lc ];

  meta = {
    inherit description;
    mainProgram = if pname == "taggr-tui" then "taggr" else pname;
    platforms = lib.platforms.linux;
  };
}

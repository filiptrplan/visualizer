{
  lib,
  rustPlatform,
  makeWrapper,
  makeDesktopItem,
  copyDesktopItems,
  bash,
  chromium,
  coreutils,
  pipewire,
  systemd,
  util-linux,
}:

rustPlatform.buildRustPackage {
  pname = "visualizer";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./listener/Cargo.toml
      ./listener/Cargo.lock
      ./listener/src
      ./style-lab/play.sh
      ./style-lab/world.html
      (lib.fileset.fileFilter (file: file.hasExt "js") ./style-lab)
    ];
  };
  cargoRoot = "listener";
  buildAndTestSubdir = "listener";
  cargoLock.lockFile = ./listener/Cargo.lock;

  nativeBuildInputs = [
    makeWrapper
    copyDesktopItems
  ];
  buildInputs = [ bash ];

  # The page sits next to play.sh, and the listener is told to serve it from there.
  postInstall = ''
    share=$out/share/visualizer
    mkdir -p $share $out/libexec
    cp -r style-lab $share/
    mv $out/bin/listener $out/libexec/listener
    wrapProgram $out/libexec/listener \
      --add-flags "--root $share" \
      --prefix PATH : ${lib.makeBinPath [ pipewire systemd ]}
    chmod +x $share/style-lab/play.sh
    patchShebangs --host $share/style-lab/play.sh
    makeWrapper $share/style-lab/play.sh $out/bin/visualizer \
      --set VISUALIZER_LISTENER $out/libexec/listener \
      --prefix PATH : ${
        lib.makeBinPath [
          chromium
          coreutils
          util-linux
        ]
      }
  '';

  desktopItems = [
    (makeDesktopItem {
      name = "visualizer";
      desktopName = "Visualizer";
      comment = "3D worlds that react to the music";
      exec = "visualizer";
      icon = "applications-multimedia";
      categories = [
        "AudioVideo"
        "Audio"
      ];
    })
  ];

  meta = {
    description = "3D worlds that react to whatever your speakers are playing";
    homepage = "https://github.com/filiptrplan/visualizer";
    license = lib.licenses.mit;
    platforms = lib.platforms.linux;
    mainProgram = "visualizer";
  };
}

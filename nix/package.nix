{
  lib,
  buildNpmPackage,
  importNpmLock,
  rustPlatform,
  pkg-config,
  wrapGAppsHook3,
  makeWrapper,
  webkitgtk_4_1,
  gtk3,
  glib,
  cairo,
  pango,
  atk,
  gdk-pixbuf,
  librsvg,
  libsoup_3,
  dbus,
  openssl,
}:

let
  version = (lib.importJSON ../package.json).version;

  # Linux desktop conventions use the reverse-DNS id from data/linux/, which
  # differs from tauri.conf.json's `com.minidiarium`.
  appId = "io.github.fjrevoredo.mini-diarium";

  src = lib.cleanSourceWith {
    src = ../.;
    filter =
      path: type:
      let
        rel = lib.removePrefix (toString ../. + "/") (toString path);
        isUnder = dir: rel == dir || lib.hasPrefix "${dir}/" rel;
      in
      !(
        lib.any isUnder [
          "node_modules"
          "dist"
          "target"
          "result"
          # These paths do not affect the build, so an edit to them must not
          # invalidate the (expensive) Rust+npm build. Without .agents, the npm
          # postinstall (scripts/sync-skills.js) has no skills to link and skips.
          "flake.nix"
          "flake.lock"
          "nix"
          ".agents"
          ".github"
          "benchmarks"
          "e2e"
          "flatpak"
          "msix"
          "website"
        ]
        # The core crate include_str!()s files from docs/user-plugins. "docs"
        # itself must stay in: Nix does not enter a directory that is excluded.
        || (lib.hasPrefix "docs/" rel && !(isUnder "docs/user-plugins"))
      );
  };

  # Stage 1: build the SolidJS frontend (vite) into dist/.
  frontend = buildNpmPackage {
    pname = "mini-diarium-frontend";
    inherit version src;

    # Derive npm dependencies directly from package-lock.json integrity hashes
    # so version-only bumps never require refreshing a fixed-output hash.
    npmDeps = importNpmLock {
      npmRoot = src;
    };
    npmConfigHook = importNpmLock.npmConfigHook;

    # The repo pins peer-dependency overrides; npm needs the legacy resolver.
    npmFlags = [ "--legacy-peer-deps" ];

    # esbuild ships its platform binary as a locked optionalDependency
    # (@esbuild/linux-*), so npm installs it offline from the cache — no
    # ESBUILD_BINARY_PATH override (which would force a version mismatch).
    # Skip the puppeteer chromium download (mermaid-cli dev dependency).
    PUPPETEER_SKIP_DOWNLOAD = "1";

    # Only the web assets are needed; the tauri CLI / native bits are unused here.
    npmBuildScript = "build";

    installPhase = ''
      runHook preInstall
      mkdir -p $out
      cp -r dist $out/dist
      runHook postInstall
    '';
  };
in
rustPlatform.buildRustPackage {
  pname = "mini-diarium";
  inherit version src;

  # Virtual workspace: the manifest and Cargo.lock live at the repo root, but we
  # only build the app crate, which pulls in the in-tree path deps mini-diarium-core
  # and (transitively) mini-diarium-crypto. The source filter already includes
  # crates/**, and cargoLock.lockFile resolves the new path-dep automatically.
  cargoRoot = ".";
  buildAndTestSubdir = "src-tauri";

  cargoLock = {
    lockFile = ../Cargo.lock;
  };

  # Production build must embed the bundled frontend assets.
  buildFeatures = [ "custom-protocol" ];

  # Tests use direct DB connections and are run via `cargo test`, not as part of
  # the packaged release build.
  doCheck = false;

  nativeBuildInputs = [
    pkg-config
    wrapGAppsHook3
    makeWrapper
  ];

  buildInputs = [
    webkitgtk_4_1
    gtk3
    glib
    cairo
    pango
    atk
    gdk-pixbuf
    librsvg
    libsoup_3
    dbus
    openssl
  ];

  # tauri::generate_context! embeds ../dist (relative to src-tauri) at compile
  # time, so the built frontend must be present before cargo runs.
  postPatch = ''
    rm -rf dist
    cp -r ${frontend}/dist ./dist
  '';

  # cargoInstallHook installs the `mini-diarium` binary into $out/bin from the
  # correct (per-triple) target dir; we add the resources alongside it.
  postInstall = ''
    # Bundled fonts — resolved at runtime via MINI_DIARIUM_FONTS_DIR (see wrapper).
    install -Dm644 -t $out/share/mini-diarium/fonts fonts/*.ttf

    # Desktop integration.
    install -Dm644 data/linux/${appId}.desktop \
      $out/share/applications/${appId}.desktop
    install -Dm644 data/linux/${appId}.metainfo.xml \
      $out/share/metainfo/${appId}.metainfo.xml

    install -Dm644 src-tauri/icons/32x32.png \
      $out/share/icons/hicolor/32x32/apps/${appId}.png
    install -Dm644 src-tauri/icons/128x128.png \
      $out/share/icons/hicolor/128x128/apps/${appId}.png
    install -Dm644 src-tauri/icons/128x128@2x.png \
      $out/share/icons/hicolor/256x256/apps/${appId}.png

    install -Dm644 LICENSE \
      $out/share/licenses/mini-diarium/LICENSE
  '';

  # wrapGAppsHook3 collects args here; point the app at the store fonts dir and
  # work around a common webkitgtk-on-Nix rendering failure.
  preFixup = ''
    gappsWrapperArgs+=(
      --set MINI_DIARIUM_FONTS_DIR "$out/share/mini-diarium/fonts"
      --set-default WEBKIT_DISABLE_DMABUF_RENDERER 1
    )
  '';

  meta = {
    description = "An encrypted, local-first desktop journaling application";
    homepage = "https://fenmark.app";
    license = lib.licenses.mit;
    platforms = lib.platforms.linux;
    mainProgram = "mini-diarium";
  };
}

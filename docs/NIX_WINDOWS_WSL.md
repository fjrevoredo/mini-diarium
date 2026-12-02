# Running Nix from Windows with WSL

On Windows, a Linux WSL distribution can run Nix without a system-wide Nix
installation. The method below uses the third-party
[nix-portable](https://github.com/DavHau/nix-portable) binary and keeps its
store in a task-specific temporary directory. It requires WSL, an x86-64 Linux
distribution, internet access, and sufficient temporary disk space. The binary
is downloaded and executed locally; review its upstream release and trust it
before running it.

Run these commands **inside WSL**, adjusting the checkout path for your
machine. The commands below were checked with Ubuntu on this Windows machine
on 2026-12-02 and nix-portable v012.

```bash
cd /mnt/d/Repos/mini-diarium
task_nix_dir=$(mktemp -d /tmp/fenmark-nix-XXXXXXXX)
curl -fL --retry 2 -o "$task_nix_dir/nix-portable" \
  https://github.com/DavHau/nix-portable/releases/download/v012/nix-portable-x86_64
chmod 700 "$task_nix_dir/nix-portable"
export NP_LOCATION="$task_nix_dir/state"
export NP_RUNTIME=proot
"$task_nix_dir/nix-portable" nix --version
```

`NP_RUNTIME=proot` avoids a private mount namespace error observed under WSL.
Keep this shell open: the following commands use its `task_nix_dir` and
`NP_LOCATION`. Nix downloads dependencies on first use; the temporary store can
grow substantially.

To refresh `npmDepsHash` after changing `package-lock.json`, run:

```bash
"$task_nix_dir/nix-portable" nix run \
  --extra-experimental-features 'nix-command flakes' --option sandbox false \
  nixpkgs#prefetch-npm-deps -- package-lock.json
```

Copy the printed `sha256-...` value to `npmDepsHash` in
[`nix/package.nix`](../nix/package.nix). On 2026-12-02 the result also
matched the prefetch tool from the Nixpkgs revision in `flake.lock`. Do not
copy that old value for a different lockfile.

To evaluate the full Linux package without building it:

```bash
"$task_nix_dir/nix-portable" nix build \
  --extra-experimental-features 'nix-command flakes' --option sandbox false \
  .#default --no-link --dry-run
```

Remove `--dry-run` to request a full build. The full build was **not**
verified in this setup: the dry run listed hundreds of derivations and a build
can require considerable time and disk space. This produces a Linux package,
not a Windows installer. With `sandbox false`, Nix build steps run without
Nix's normal build sandbox; use this only for trusted source and dependencies.
A successful prefetch or dry run does not prove that the full package builds;
verify the Nix CI workflow separately.

When finished, remove only the temporary directory created above:

```bash
case "$task_nix_dir" in
  /tmp/fenmark-nix-????????) rm -rf -- "$task_nix_dir" ;;
  *) printf '%s\n' 'Refusing to remove an unexpected path' >&2 ;;
esac
unset NP_LOCATION NP_RUNTIME task_nix_dir
```

If WSL or the portable runtime is unavailable, the Nix workflow can report a
stale hash after an authorized push. It does not update the repository: copy
the reported hash, commit the correction, and verify CI on the corrected commit.

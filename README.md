# vpnsmgr-rs

A cross-platform **SoftEther VPN Server Manager** for Windows, Linux and macOS,
written in Rust with [gpui](https://gpui-kit.com). It manages `vpnserver` and
`vpnbridge` through the server's built-in JSON-RPC API.

> Status: in development.

## Requirements

- SoftEther VPN Server/Bridge **4.29 or newer** with the JSON-RPC API enabled
  (the default; it is off only if `DisableJsonRpcWebApi` is `true`).
- A GPU driver: Metal (macOS), DirectX 11 (Windows) or Vulkan (Linux).
  Headless VMs and some remote-desktop sessions may not provide one.
- Linux runtime libraries (present on every desktop install): Vulkan loader,
  Wayland or X11, xkbcommon, fontconfig, freetype.

## Building from source

```sh
./scripts/linux-deps.sh     # Linux only: build dependencies
cargo build --release -p vpnsmgr
```

## License

Apache-2.0, like SoftEther VPN.

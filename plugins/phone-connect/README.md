# Phone connect

A tab and a Dashboard panel that show a QR code. Scanning it opens Papote in the phone's browser, signed in, on the same backend.

- **Desktop app:** the tab's switch turns on a LAN https listener in Papote's server (self-signed certificate). The phone must be on the same network and accepts the certificate once.
- **Remote backend:** the code holds the backend's address; always on.
- Needs Settings › Experimental › Remote backend.

The QR code holds the access key (`<origin>/#key=<hex>`): anyone who photographs it gets in. The shell removes the key from the address as soon as the phone's page loads and uses it once for the sign-in.

## How it works

No backend. The views call the server's `phone.pairing`, `phone.enable` and `phone.disable` through the shell's `papote:phone.*` host calls (`shell/src/plugins/hostCalls.ts`), which the server allows only to a plugin granted `permissions.host: ["pairing"]` (this one). The code is encoded by `views/qr.ts` (byte mode, level L, versions 1 to 10) and drawn as SVG by `ui-svg`.

```
pnpm install
pnpm --filter papote-plugin-phone-connect build
pnpm --filter papote-plugin-phone-connect test
```

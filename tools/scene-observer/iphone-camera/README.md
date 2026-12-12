# iPhone camera for the scene observer

The iPhone processes its rear camera in Chrome or Safari and uploads a JPEG plus a half-size PNG mask over HTTPS. The station keeps the latest frame in memory. MediaPipe scripts and models come from the installed, version-pinned npm package and are served from the same origin. The empty-room reference stays in the capture browser's local storage.

Use Node.js 20.9 or newer. From the repository root, install the camera station's dependencies:

```sh
npm ci --prefix tools/scene-observer/iphone-camera
```

Supply a TLS private key and certificate chain in PEM format from outside the repository. The certificate must cover the host or IP in the URL and the iPhone must trust its issuer. Replace the sample hostname with the station's name or IP reachable from the iPhone.

```sh
node tools/scene-observer/iphone-camera/server.mjs \
  --origin https://camera.example:8896 \
  --tls-cert /path/to/certificate-chain.pem \
  --tls-key /path/to/private-key.pem
```

If the station resolves the advertised hostname to a different address, add `--bind <local-address>`. Open the printed `/capture` URL in Chrome or Safari, enter the printed six-digit PIN, then tap **Spustit kameru** and grant camera access. The PIN lasts eight hours. A new pairing replaces the previous uploader. **Uložit prázdnou místnost** saves the current empty view for background comparison.

The observer reads from `http://127.0.0.1:19006` on the same station. Use `--feed-port <port>` for isolated test instances.

- `GET /status` returns the camera ID, current dimensions, sequence, capture time and timing diagnostics.
- `GET /packed` returns `application/x-neon-matte` with a four-byte big-endian JPEG length, then JPEG and PNG mask bytes. A full-view upload returns the composed PNG here.
- `GET /frame` returns the composed transparent PNG.
- `GET /raw.jpg` requests full-view JPEGs and returns the latest available one. Poll this endpoint while the raw view is needed.

The image routes return HTTP 204 when no matching image is available, when the image is older than three seconds or when `?after=<sequence>` equals its sequence. A successful image response includes `X-Frame-Sequence`, `X-Camera-Id` and `X-Capture-Time-Ms`.

`npm run test:observer` includes the handler test and needs no camera dependencies. With the station dependencies installed and `openssl` on PATH, `npm test --prefix tools/scene-observer/iphone-camera` tests the real HTTPS server on isolated loopback ports using a temporary TLS certificate and synthetic images.

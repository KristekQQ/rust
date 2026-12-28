# Karambol VR v prohlížeči

Na stránce hraje ukázkovou partii bot. V prohlížeči brýlí zvol **Hrát ve VR**.
Ke stolu můžeš dojít nebo se přiblížit levou páčkou. Podrž obě boční tlačítka,
levou rukou veď tágo a pravou proveď strk. Výška a směr tága určují bod zásahu.

## Sestavení

Z kořene repozitáře spusť následující příkazy. Potřebuješ Rust s cílem
`wasm32-unknown-unknown`, CLI `wasm-bindgen` ve verzi z místního `Cargo.lock` a Python 3.

```sh
./examples/karambol/build.sh
node --test examples/karambol/xr.test.mjs
python3 -m http.server 8800 --bind 127.0.0.1 --directory output/karambol-web
```

Na počítači otevři [lokální ukázku](http://127.0.0.1:8800/).
Pro WebXR v brýlích vystav celý obsah `output/karambol-web` přes HTTPS.
Cílový adresář sestavení můžeš změnit nastavením `KARAMBOL_WEB_OUT` na absolutní cestu.

Fyziku a scénu sdílí web s [nativní hrou pro Quest](../../native/karambol/README.md).

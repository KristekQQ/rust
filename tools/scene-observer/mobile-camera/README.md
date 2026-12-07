# Mobile spectator camera

This is the source snapshot of the Motorola mixed-reality capture station. To recreate the local workstation setup, copy this directory to a private working directory. Install the Python packages in a virtual environment and unpack the pinned browser model there.

```sh
python3 -m venv .venv
.venv/bin/pip install -r requirements.txt
npm pack @mediapipe/selfie_segmentation@0.1.1675465747
tar -xzf mediapipe-selfie_segmentation-0.1.1675465747.tgz
```

Run the following processes from that directory in separate terminals.

```sh
python3 -m http.server 18997 --bind 127.0.0.1
.venv/bin/python bridge.py
.venv/bin/python rtc_link.py
MOTO_CAMERA_SERIAL=YOUR_DEVICE_SERIAL python3 keep-usb-route.py
```

Replace the serial placeholder with the camera phone's hardware serial. Open `http://localhost:18997/?observer=wifi` in Chrome on the connected phone, grant camera access and save the empty room from the final tripod position. The room reference stays local. Select Mobil in the observer. For calibration frame pairing, set `MOTO_CAMERA_PYTHON` to this virtual environment's absolute Python path when starting the observer server.

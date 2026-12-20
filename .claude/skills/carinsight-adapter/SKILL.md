---
name: carinsight-adapter
description: "Find a BLE OBD adapter, choose the correct device and inspect GATT compatibility. Quét Bluetooth, tìm và ghép đúng adapter."
---

# Identify the transport

Read `crates/car-app/src/ble.rs` and the adapter section of `README.md`. Establish BLE vs Bluetooth Classic, Wi-Fi or USB from the model and documentation. This app expects BLE notifications plus write with response. A Classic-only adapter requires a different transport.

- With permission to scan, use the local Python environment with Bleak and `toolkit.py adapter --scan --prefix NEXAS`. Substitute the actual advertised prefix. The filter is case sensitive. Do not assume NEXAS when there is no result. Check host permissions, adapter power and competing apps first.
- If several devices match, ask the user to choose using short local aliases. Keep peripheral identifiers local. A scan alone does not authorize connecting.
- When authorized to inspect the selected device, enumerate GATT services without writes. Match notify and write properties to vendor documentation. The defaults are FFF0 / FFF1 / FFF2. Check full UUIDs for custom devices because the bundled helper shortens UUIDs. Never guess a writable characteristic.
- Keep confirmed settings in the four BLE fields of the local `.env`, preserving unrelated configuration. The Python probe uses explicit flags. The app uses build settings. A desktop BLE identifier may differ on iPhone.

Return transport, compatibility, selection confidence and the next diagnostic step. Do not infer ECU access from a BLE advertisement.

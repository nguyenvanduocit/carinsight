# Open-Source References

## Mobile Apps

### AndrOBD (Android, GPLv3)
- GitHub: https://github.com/fr3ts0n/AndrOBD (1.9k stars)
- Bluetooth/USB/Wi-Fi connectivity
- Live data streaming + recording
- Chart visualization, CSV export
- Plugin architecture (MQTT, GPS, accelerometer)
- Demo mode với simulated data
- Kiến trúc: Gradle modular (`androbd/`, `library/`, `plugin/`)

### SwiftOBD2 (iOS/macOS, Swift)
- GitHub: https://github.com/kkonteh97/SwiftOBD2
- Modern Swift package, Combine framework
- Async/await patterns
- Real-time data via publishers
- BLE + Wi-Fi support
- Built-in testing emulator
- iOS 14.0+, macOS 11.0+
- **Tham khảo tốt nhất cho BLE implementation**

## Python Libraries

### python-OBD (GPL v2)
- GitHub: https://github.com/brendan-w/python-OBD
- Auto-connects USB/Bluetooth
- 20+ diagnostic parameters
- Unit conversion
- Async support
- **Tham khảo logic parse PID**

### pyOBD
- GitHub: https://github.com/barracuda-fsh/pyobd
- Python 3, dùng python-OBD
- GUI application

## Testing & Emulation

### ELM327-emulator (Python)
- GitHub: https://github.com/Ircama/ELM327-emulator
- Multi-ECU simulation
- **Dùng để test không cần xe thật**

## Arduino/Embedded

### ELMduino
- GitHub: https://github.com/PowerBroker2/ELMduino
- Arduino library cho car hacking

## Utilities

### ExpressOBD (MIT)
- GitHub: https://github.com/jglim/ExpressOBD
- Simple utility xóa MIL (Check Engine Light)

## Rust Crates tham khảo

### obd2
- https://lib.rs/crates/obd2
- ELM327 interface, hiện chỉ USB/UART
- Cần fork/adapt cho BLE transport
- Trait: `commands::Obd2DataRetrieval`

### ecu_diagnostics
- https://github.com/rnd-ash/ecu_diagnostics
- OBD2 sensor data, read/clear DTCs
- UDS/KWP2000 support
- Safe read-only operations

### automotive_diag
- https://crates.io/crates/automotive_diag
- UDS (ISO-14229-1), KWP2000, OBD-II, DoIP

### libautomotive
- https://crates.io/crates/libautomotive
- CAN, CAN-FD, ISO-TP, J1939, ISOBUS
- OSI layer model

## External Resources

### Technical Docs
- ELM327 Datasheet: https://www.elmelectronics.com/wp-content/uploads/2016/07/ELM327DS.pdf
- SAE J1979 PIDs: https://en.wikipedia.org/wiki/OBD-II_PIDs
- CSS Electronics PID Table: https://www.csselectronics.com/pages/obd2-pid-table-on-board-diagnostics-j1979
- OBD-II Protocols Guide: https://garagepro.shop/blogs/all-things-obd/obd2-protocols-guide-can-kwp

### Community
- OBDb GitHub: https://github.com/OBDb/SAEJ1979
- Torque Pro PID database
- Car Scanner community PIDs

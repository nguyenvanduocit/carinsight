//! GPS for the trip's Latitude/Longitude columns: a CoreLocation manager whose fixes are sent to the logger.
//! It runs only during a trip ([`set_active`]), so a parked car costs the phone no GPS power.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::sync::mpsc::Sender;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_core_location::{
    CLLocation, CLLocationManager, CLLocationManagerDelegate, kCLLocationAccuracyBest,
};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol};

/// Latitude, longitude in degrees.
pub type Fix = (f64, f64);

pub struct Ivars {
    fixes: Sender<Fix>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; Gps does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    pub struct Gps;

    unsafe impl NSObjectProtocol for Gps {}

    unsafe impl CLLocationManagerDelegate for Gps {
        #[unsafe(method(locationManager:didUpdateLocations:))]
        fn did_update(&self, _manager: &CLLocationManager, locations: &NSArray<CLLocation>) {
            if let Some(last) = locations.lastObject() {
                let c = unsafe { last.coordinate() };
                // A negative accuracy marks an invalid fix.
                if unsafe { last.horizontalAccuracy() } >= 0.0 {
                    let _ = self.ivars().fixes.send((c.latitude, c.longitude));
                }
            }
        }
    }
);

thread_local! {
    /// The manager and its delegate live as long as the app; CoreLocation holds the delegate weakly.
    static KEEP: RefCell<Option<(Retained<CLLocationManager>, Retained<Gps>)>> = const { RefCell::new(None) };
}

/// Sets up the manager on the main thread and asks for permission; fixes go to `fixes` once [`set_active`] turns
/// updates on. Does nothing off the main thread.
pub fn start(fixes: Sender<Fix>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let gps: Retained<Gps> = {
        let this = Gps::alloc(mtm).set_ivars(Ivars { fixes });
        unsafe { msg_send![super(this), init] }
    };
    let manager = unsafe { CLLocationManager::new() };
    unsafe {
        manager.setDelegate(Some(ProtocolObject::from_ref(&*gps)));
        manager.setDesiredAccuracy(kCLLocationAccuracyBest);
        #[cfg(target_os = "ios")]
        {
            // Keeps fixes coming while the phone is locked during a trip (UIBackgroundModes location).
            manager.setAllowsBackgroundLocationUpdates(true);
            manager.setPausesLocationUpdatesAutomatically(false);
        }
        manager.requestAlwaysAuthorization();
    }
    KEEP.with(|k| *k.borrow_mut() = Some((manager, gps)));
}

/// Turns location updates on (a trip started) or off (it ended). Callable from any thread.
pub fn set_active(on: bool) {
    dispatch2::DispatchQueue::main().exec_async(move || {
        KEEP.with(|k| {
            if let Some((manager, _)) = k.borrow().as_ref() {
                if on {
                    unsafe { manager.startUpdatingLocation() };
                } else {
                    unsafe { manager.stopUpdatingLocation() };
                }
            }
        });
    });
}

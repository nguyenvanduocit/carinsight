#!/usr/bin/env bash
# Build CarInsight for iOS and install it on the paired iPhone (adapted from Cove's scripts/install-ios.sh).
#   scripts/install-ios.sh
# .env (see .env.example): CARINSIGHT_IOS_TEAM signs the app; CARINSIGHT_SHADCN_PATH, CARINSIGHT_SERVER and
# CARINSIGHT_APP_TOKEN (or legacy CARINSIGHT_UPLOAD_TOKEN) go to the build through scripts/cargo. IOS_DEVICE / IOS_PROFILE override the defaults.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -f .env ]]; then
    while IFS='=' read -r key value; do
        if [[ $key =~ ^[A-Z_][A-Z0-9_]*$ && -z ${!key+set} ]]; then export "$key=$value"; fi
    done <.env
fi

bundle_id="${IOS_BUNDLE_ID:?set IOS_BUNDLE_ID for your provisioning profile}"
team="${CARINSIGHT_IOS_TEAM:?set CARINSIGHT_IOS_TEAM to your Apple Developer Team ID}"
target=aarch64-apple-ios
export IPHONEOS_DEPLOYMENT_TARGET=17.0
scripts/cargo build -p car-app --release --target "$target"

mkdir -p target/ios
staging="$(mktemp -d target/ios/package.XXXXXXXX)"
app="$staging/CarInsight.app"
mkdir "$app"
cp "target/$target/release/car-app" "$app/car-app"
cat >"$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key><string>$bundle_id</string>
    <key>CFBundleExecutable</key><string>car-app</string>
    <key>CFBundleName</key><string>CarInsight</string>
    <key>CFBundleDisplayName</key><string>CarInsight</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>0.1.0</string>
    <key>CFBundleVersion</key><string>$(date +%s)</string>
    <key>CFBundleSupportedPlatforms</key><array><string>iPhoneOS</string></array>
    <key>MinimumOSVersion</key><string>$IPHONEOS_DEPLOYMENT_TARGET</string>
    <key>LSRequiresIPhoneOS</key><true/>
    <key>UIDeviceFamily</key><array><integer>1</integer></array>
    <key>UIRequiredDeviceCapabilities</key><array><string>arm64</string></array>
    <key>UILaunchScreen</key><dict/>
    <key>UISupportedInterfaceOrientations</key><array><string>UIInterfaceOrientationPortrait</string></array>
    <key>UIBackgroundModes</key><array><string>bluetooth-central</string><string>location</string></array>
    <key>NSBluetoothAlwaysUsageDescription</key>
    <string>CarInsight connects to your car's OBD adapter to log trips.</string>
    <key>NSLocationWhenInUseUsageDescription</key>
    <string>CarInsight records where each trip starts and ends.</string>
    <key>NSLocationAlwaysAndWhenInUseUsageDescription</key>
    <string>CarInsight records where each trip starts and ends, also while the phone is locked.</string>
    <key>UIFileSharingEnabled</key><true/>
    <key>LSSupportsOpeningDocumentsInPlace</key><true/>
</dict>
</plist>
PLIST

xcrun actool crates/car-app/assets/Assets.xcassets --compile "$app" --app-icon AppIcon \
    --platform iphoneos --target-device iphone --minimum-deployment-target "$IPHONEOS_DEPLOYMENT_TARGET" \
    --output-partial-info-plist "$staging/icons.plist"
/usr/libexec/PlistBuddy -c "Merge $staging/icons.plist" "$app/Info.plist"

profile="${IOS_PROFILE:?set IOS_PROFILE to your own provisioning profile}"
cp "$profile" "$app/embedded.mobileprovision"
decoded="$staging/profile.plist"
entitlements="$staging/entitlements.plist"
security cms -D -i "$profile" >"$decoded"
identity="$(python3 -c 'import plistlib,hashlib,sys; print(hashlib.sha1(plistlib.load(open(sys.argv[1],"rb"))["DeveloperCertificates"][0]).hexdigest().upper())' "$decoded")"
cat >"$entitlements" <<ENT
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>application-identifier</key><string>$team.$bundle_id</string>
    <key>com.apple.developer.team-identifier</key><string>$team</string>
    <key>get-task-allow</key><true/>
</dict>
</plist>
ENT
codesign --force --sign "$identity" --entitlements "$entitlements" "$app"

codesign --verify --strict "$app"
if [[ -d target/ios/CarInsight.app ]]; then
    previous="$(mktemp -d "${TMPDIR:-/tmp}/carinsight-previous.XXXXXXXX")"
    mv target/ios/CarInsight.app "$previous/"
fi
mv "$app" target/ios/CarInsight.app
app=target/ios/CarInsight.app
unlink "$staging/icons.plist"
unlink "$entitlements"
unlink "$decoded"
rmdir "$staging"

device="${IOS_DEVICE:-$(xcrun devicectl list devices 2>/dev/null | awk '/iPhone/ && (/available \(paired\)/ || / connected /) {print $3; exit}')}"
[[ -n $device ]] || { echo "No paired iPhone is available; connect it or set IOS_DEVICE" >&2; exit 1; }
xcrun devicectl device install app --device "$device" "$app"
xcrun devicectl device process launch --device "$device" "$bundle_id"

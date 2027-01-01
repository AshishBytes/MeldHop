"""Reject successful Gradle builds that discovered no tests or skipped a suite."""

from pathlib import Path
import sys
import xml.etree.ElementTree as ET


def verify(build, kind):
    location, required = {
        "unit": ("test-results/testCoreDebugUnitTest", {"AccessibilityPrefsTest", "AppearanceTest", "DownloadTest",
                "InboxMigrationTest", "LanSharePolicyTest", "PhoneIntegrationTest", "UpdateManifestTest"}),
        "device": ("outputs/androidTest-results/connected", {"NavigationTest", "BridgeTest"}),
    }[kind]
    executed = set()
    for report in (build / location).rglob("TEST-*.xml"):
        for case in ET.parse(report).iter("testcase"):
            if any(case.find(tag) is not None for tag in ("failure", "error", "skipped")):
                raise SystemExit(f"Unsuccessful test in {report.name}")
            executed.add(case.get("classname", "").split(".")[-1])
    if missing := required - executed:
        raise SystemExit(f"Missing {kind} suites: {sorted(missing)}")
    print(f"Executed {kind} suites: {sorted(executed)}")


if __name__ == "__main__":
    verify(Path("apps/android/app/build"), sys.argv[1])

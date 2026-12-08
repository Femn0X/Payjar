"""Check static privacy settings and synchronize the two policy copies."""
from pathlib import Path
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[2]
ANDROID = ROOT / "react-ide/android/app/src/main"
ns = "{http://schemas.android.com/apk/res/android}"
app = ET.parse(ANDROID / "AndroidManifest.xml").getroot().find("application")
assert app is not None
assert app.get(ns + "allowBackup") == "false"
assert app.get(ns + "fullBackupContent") == "false"
assert app.get(ns + "dataExtractionRules") == "@xml/payjar_data_extraction_rules"
rules = ET.parse(ANDROID / "res/xml/payjar_data_extraction_rules.xml").getroot()
domains = {"root", "file", "database", "sharedpref", "external", "device_root",
           "device_file", "device_database", "device_sharedpref"}
for mode in ("cloud-backup", "device-transfer"):
    section = rules.find(mode)
    assert section is not None
    assert {node.get("domain") for node in section.findall("exclude")
            if node.get("path") == "."} == domains
site = (ROOT / "docs/datenschutz.html").read_text(encoding="utf-8")
bundled = (ROOT / "react-ide/public/datenschutz.html").read_text(encoding="utf-8")
def body(html):
    return html.split('<main class="wrap legal">', 1)[1].split('</main>', 1)[0]
assert body(site) == body(bundled), "Privacy policy copies differ"
print("Android backup exclusions and privacy notice synchronization passed")

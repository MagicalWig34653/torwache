//! Netze der Ausnahmeliste und der eingetragenen Proxys; Sitekey einer Aufgabe.

use pruefung::einstellungen::Netz;
use pruefung::{Schluessel, Vorgabe};

#[test]
fn netz_enthaelt_nur_eigene_adressen() {
    let hat = |netz: &str, ip: &str| Netz::lies(netz).unwrap().enthaelt(ip.parse().unwrap());
    assert!(hat("192.0.2.0/24", "192.0.2.255"));
    assert!(!hat("192.0.2.0/24", "192.0.3.0"));
    assert!(hat("192.0.2.7", "192.0.2.7"));
    assert!(!hat("192.0.2.7", "192.0.2.8"));
    assert!(hat("2001:db8::/32", "2001:db8:ffff::1"));
    assert!(!hat("2001:db8::/32", "2001:db9::1"));
    assert!(hat("10.0.0.0/8", "::ffff:10.1.2.3"));
    assert!(!hat("10.0.0.0/8", "2001:db8::1"));
    for unsinn in ["", "example.org", "192.0.2.0/33", "192.0.2.0/0", "::/0"] {
        assert_eq!(Netz::lies(unsinn), None, "{unsinn}");
    }
}

#[test]
fn sitekey_nur_aus_echter_aufgabe() {
    let schluessel = Schluessel::neu(&[1; 32]).unwrap();
    let vorgabe = Vorgabe {
        sitekey: "sk_netz",
        action: "a",
        host: "example.org",
        bits: 10,
        mindestalter_ms: 0,
    };
    let aufgabe = schluessel.aufgabe(&vorgabe, [1; 16], 0);
    assert_eq!(schluessel.sitekey_von(&aufgabe).as_deref(), Some("sk_netz"));
    let fremd = Schluessel::neu(&[2; 32]).unwrap();
    assert_eq!(fremd.sitekey_von(&aufgabe), None);
}

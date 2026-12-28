//! Checks every format against OpenSSL and Java's keytool, in both directions. Skipped where they aren't installed.
use runevault::{cert::*, key::*, make::*, store::*};
use std::{path::PathBuf, process::Command, sync::Arc, time::{SystemTime, UNIX_EPOCH}};

fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64 }
struct Dir(PathBuf);
impl Dir {
    fn new(n: &str) -> Option<Dir> { for t in ["openssl", "keytool"] { if Command::new(t).arg("version").output().is_err() { eprintln!("skipped: no {t}"); return None; } } let d = std::env::temp_dir().join(format!("runevault-{n}-{}", std::process::id())); std::fs::remove_dir_all(&d).ok(); std::fs::create_dir_all(&d).unwrap(); Some(Dir(d)) }
    fn sh(&self, c: &str) -> String { let o = Command::new("sh").arg("-ec").arg(c).current_dir(&self.0).output().unwrap(); let t = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)); assert!(o.status.success(), "{c}\n{t}"); t }
    fn get(&self, f: &str) -> Vec<u8> { std::fs::read(self.0.join(f)).unwrap() }
    fn put(&self, f: &str, b: &[u8]) { std::fs::write(self.0.join(f), b).unwrap() }
}
impl Drop for Dir { fn drop(&mut self) { std::fs::remove_dir_all(&self.0).ok(); } }
fn wrong(r: Result<Opened, OpenErr>) { assert!(matches!(r, Err(OpenErr::Password)), "{:?}", r.err()) }

#[test] fn reads_what_openssl_writes() {
    let Some(d) = Dir::new("read") else { return };
    for (n, how) in [("rsa", "-newkey rsa:2048"), ("p256", "-newkey ec -pkeyopt ec_paramgen_curve:P-256"), ("p384", "-newkey ec -pkeyopt ec_paramgen_curve:P-384"), ("p521", "-newkey ec -pkeyopt ec_paramgen_curve:P-521"), ("ed", "-newkey ed25519"), ("pss", "-newkey rsa:2048 -sigopt rsa_padding_mode:pss -sha384")] {
        d.sh(&format!("openssl req -x509 {how} -nodes -keyout {n}.key -out {n}.pem -days 90 -subj '/C=CA/O=Rune Test/CN={n}.example.com' -addext 'subjectAltName=DNS:{n}.example.com,IP:10.0.0.1'; openssl x509 -in {n}.pem -outform der -out {n}.cer; cat {n}.pem {n}.key > {n}.both; openssl pkey -in {n}.key -outform der -out {n}.p8; openssl pkcs8 -topk8 -in {n}.key -out {n}.enc -passout pass:s3cret -v2 aes-256-cbc; openssl pkcs8 -topk8 -in {n}.key -out {n}.scrypt -passout pass:s3cret -scrypt; openssl pkcs12 -export -in {n}.pem -inkey {n}.key -name {n} -passout pass:s3cret -out {n}.pfx; openssl pkcs12 -export -legacy -in {n}.pem -inkey {n}.key -name {n} -passout pass:s3cret -out {n}.old.pfx; openssl pkcs12 -export -in {n}.pem -inkey {n}.key -passout pass: -out {n}.empty.pfx; openssl crl2pkcs7 -nocrl -certfile {n}.pem -out {n}.p7b; openssl crl2pkcs7 -nocrl -certfile {n}.pem -outform der -out {n}.p7c; openssl req -new -key {n}.key -subj /CN={n} -addext 'subjectAltName=DNS:a.b' -out {n}.csr"));
        let o = open(&d.get(&format!("{n}.both")), None).unwrap(); assert_eq!(o.items.len(), 1, "{n}: key and certificate should pair"); assert!(o.items[0].key.is_some());
        let c = o.items[0].cert().unwrap().clone();
        assert_eq!(c.title(), format!("{n}.example.com")); assert_eq!(c.x.sans, [format!("{n}.example.com"), "10.0.0.1".into()]); assert_eq!(c.signed_by(&c), Some(true), "{n}: signature");
        let mut bent = c.der.clone(); let at = bent.windows(9).position(|w| w == b"Rune Test").unwrap(); bent[at] = b'P'; let at = bent.windows(9).rposition(|w| w == b"Rune Test").unwrap(); bent[at] = b'P'; let bent = Cert::read(&bent).unwrap(); assert_ne!(bent.signed_by(&bent), Some(true), "{n}: altered certificate must fail");
        let want = d.sh(&format!("openssl x509 -in {n}.pem -noout -fingerprint -sha256 -serial")); assert_eq!(want.lines().next().unwrap().split('=').nth(1).unwrap().replace(':', ""), c.sha256); assert_eq!(want.lines().nth(1).unwrap().split('=').nth(1).unwrap(), c.serial);
        for f in ["cer", "p7b", "p7c"] { assert_eq!(open(&d.get(&format!("{n}.{f}")), None).unwrap().items[0].cert().unwrap().sha256, c.sha256, "{n}.{f}"); }
        for f in ["key", "p8"] { assert_eq!(open(&d.get(&format!("{n}.{f}")), None).unwrap().items[0].spki(), c.spki, "{n}.{f}"); }
        for f in ["enc", "scrypt", "pfx", "old.pfx"] { let b = d.get(&format!("{n}.{f}")); wrong(open(&b, None)); wrong(open(&b, Some("nope"))); let o = open(&b, Some("s3cret")).unwrap(); assert_eq!((o.items.len(), o.items[0].spki()), (1, &c.spki[..]), "{n}.{f}"); assert!(o.items[0].key.is_some()); }
        assert!(open(&d.get(&format!("{n}.empty.pfx")), None).unwrap().items[0].key.is_some(), "{n}: PFX with an empty password");
        let r = open(&d.get(&format!("{n}.csr")), None).unwrap(); let r = r.items[0].req().unwrap(); assert_eq!((r.proven, &r.x.sans[..]), (Some(true), &["a.b".to_string()][..]), "{n}.csr");
    }
    d.sh("openssl rsa -in rsa.key -traditional -out t.key; openssl rsa -in rsa.key -traditional -aes256 -passout pass:pw -out t1.key; openssl rsa -in rsa.key -traditional -des3 -passout pass:pw -out t2.key; openssl ec -in p256.key -out t3.key; openssl ec -in p256.key -aes128 -passout pass:pw -out t4.key; openssl ecparam -name prime256v1 -genkey -out t5.key; openssl pkcs8 -topk8 -v2 des3 -in rsa.key -passout pass:pw -out t6.key");
    for (f, p) in [("t.key", None), ("t1.key", Some("pw")), ("t2.key", Some("pw")), ("t3.key", None), ("t4.key", Some("pw")), ("t5.key", None), ("t6.key", Some("pw"))] { if p.is_some() { wrong(open(&d.get(f), None)); wrong(open(&d.get(f), Some("no"))); } let o = open(&d.get(f), p).unwrap_or_else(|e| panic!("{f}: {e:?}")); assert!(o.items[0].key.is_some(), "{f}"); }
}

#[test] fn java_both_ways() {
    let Some(d) = Dir::new("java") else { return };
    for t in ["JKS", "JCEKS", "PKCS12"] {
        d.sh(&format!("keytool -genkeypair -alias web -keyalg RSA -keysize 2048 -dname 'CN=web.example.com' -storetype {t} -keystore {t} -storepass changeit -keypass changeit 2>&1; keytool -exportcert -alias web -keystore {t} -storepass changeit -file {t}.cer 2>&1; keytool -importcert -noprompt -alias trusted -file {t}.cer -keystore {t}.trust -storetype {t} -storepass changeit 2>&1"));
        let b = d.get(t); wrong(open(&b, Some("nope"))); let o = open(&b, Some("changeit")).unwrap(); assert_eq!(o.items.len(), 1); assert_eq!(o.items[0].alias, "web"); assert!(o.items[0].key.is_some(), "{t}: key");
        if t != "PKCS12" { let o = open(&b, None).unwrap(); assert!(o.locked && o.items[0].key.is_none()); }
        let o = open(&d.get(&format!("{t}.trust")), Some("changeit")).unwrap(); assert_eq!((o.items.len(), o.items[0].key.is_none()), (1, true), "{t} truststore");
    }
    let (ca, leaf) = pair("java.example.com", Make::Rsa2048);
    let all = [Out { item: &leaf, chain: vec![ca.cert().unwrap().clone()] }, Out { item: &ca, chain: vec![] }];
    for (how, f, t) in [(Save::Jks, "out.jks", "JKS"), (Save::Pfx, "out.pfx", "PKCS12"), (Save::PfxOld, "old.pfx", "PKCS12")] {
        d.put(f, &save(&all, how, "changeit", now()).unwrap());
        let s = d.sh(&format!("keytool -list -v -keystore {f} -storetype {t} -storepass changeit 2>&1")); assert!(s.contains("PrivateKeyEntry") && s.contains("Certificate chain length: 2") && s.contains("contains 2 entries"), "{f}\n{s}");
        d.sh(&format!("keytool -importkeystore -srckeystore {f} -srcstoretype {t} -srcstorepass changeit -destkeystore {f}.re -deststoretype PKCS12 -deststorepass changeit -noprompt 2>&1; openssl pkcs12 -in {f}.re -passin pass:changeit -nodes -nocerts | openssl pkey -noout -check"));
        let o = open(&d.get(f), Some("changeit")).unwrap(); assert_eq!(o.items.iter().filter(|i| i.key.is_some()).count(), 2, "{f} back again");
    }
    assert!(save(&all, Save::Jks, "short", now()).is_err()); assert!(save(&all, Save::Pfx, "", now()).is_err());
}
fn ask(name: &str) -> Ask { Ask { name: name.into(), org: "Rune Test".into(), country: "ca".into(), days: 90, ..Default::default() } }
fn item(der: Vec<u8>, k: Key) -> Item { Item { alias: String::new(), what: What::Cert(Arc::new(Cert::read(&der).unwrap())), key: Some(Arc::new(k)), held: false } }
fn pair(name: &str, m: Make) -> (Item, Item) {
    let ck = Key::make(m).unwrap(); let ca = item(certificate(&Ask { ca: true, days: 900, ..ask("Rune Test CA") }, &ck, None, now()).unwrap(), ck);
    let k = Key::make(m).unwrap(); let der = certificate(&Ask { sans: "alt.example.com, 10.1.2.3\nfe80::1 me@example.com".into(), ..ask(name) }, &k, Some((ca.cert().unwrap(), ca.key.as_ref().unwrap())), now()).unwrap();
    (ca, item(der, k))
}

#[test] fn openssl_accepts_what_we_make() {
    let Some(d) = Dir::new("make") else { return };
    for (m, n) in MAKE.iter().filter(|m| m.0 != Make::Rsa4096 && m.0 != Make::Rsa3072) {
        let (ca, leaf) = pair("web.example.com", *m); let one = |i: &'static str| i; let _ = one;
        let ca_out = [Out { item: &ca, chain: vec![] }]; let leaf_out = [Out { item: &leaf, chain: chain(leaf.cert().unwrap(), &[ca.cert().unwrap().clone()]) }];
        assert_eq!(leaf_out[0].chain.len(), 1, "{n}: chain");
        d.put("ca.pem", &save(&ca_out, Save::Pem, "", now()).unwrap()); d.put("leaf.cer", &save(&leaf_out, Save::Der, "", now()).unwrap());
        d.sh("openssl x509 -inform der -in leaf.cer -out leaf.pem; openssl verify -x509_strict -purpose sslserver -verify_hostname alt.example.com -CAfile ca.pem leaf.pem; openssl verify -x509_strict -verify_ip 10.1.2.3 -CAfile ca.pem leaf.pem; openssl verify -x509_strict -verify_hostname web.example.com -CAfile ca.pem leaf.pem");
        d.put("k.key", &save(&leaf_out, Save::Key, "", now()).unwrap()); d.put("e.key", &save(&leaf_out, Save::Key, "päss word", now()).unwrap());
        d.sh("openssl pkey -in k.key -noout -check; openssl pkey -in e.key -passin 'pass:päss word' -noout -check; openssl x509 -in leaf.pem -noout -pubkey > a; openssl pkey -in k.key -pubout > b; cmp a b; ! openssl pkey -in e.key -passin pass:no -noout");
        d.put("both.pem", &save(&leaf_out, Save::Both, "", now()).unwrap()); assert_eq!(open(&d.get("both.pem"), None).unwrap().items.len(), 2);
        d.put("x.p7b", &save(&leaf_out, Save::P7b, "", now()).unwrap()); assert_eq!(d.sh("openssl pkcs7 -inform der -in x.p7b -print_certs").matches("BEGIN CERT").count(), 2);
        for (h, f, l) in [(Save::Pfx, "x.pfx", ""), (Save::PfxOld, "y.pfx", "-legacy")] { d.put(f, &save(&leaf_out, h, "s3cret", now()).unwrap()); assert_eq!(d.sh(&format!("openssl pkcs12 {l} -in {f} -passin pass:s3cret -nokeys")).matches("BEGIN CERT").count(), 2, "{n} {f}"); d.sh(&format!("openssl pkcs12 {l} -in {f} -passin pass:s3cret -nodes -nocerts | openssl pkey -noout -check")); }
        // A request, signed by OpenSSL and by us.
        let k = Key::make(*m).unwrap(); let r = request(&Ask { sans: "req.example.com".into(), ..ask("req.example.com") }, &k).unwrap(); d.put("r.csr", &r);
        assert!(d.sh("openssl req -inform der -in r.csr -noout -verify -text 2>&1").contains("DNS:req.example.com"), "{n}: request");
        let der = sign(&Req::read(&r).unwrap(), 30, ca.cert().unwrap(), ca.key.as_ref().unwrap(), now()).unwrap(); d.put("s.cer", &der); d.sh("openssl x509 -inform der -in s.cer -out s.pem; openssl verify -x509_strict -verify_hostname req.example.com -CAfile ca.pem s.pem");
    }
    for m in [Make::Rsa3072, Make::Rsa4096] { let k = Key::make(m).unwrap(); d.put("b.cer", &certificate(&ask("big"), &k, None, now()).unwrap()); d.sh("openssl x509 -inform der -in b.cer -out b.pem; openssl verify -CAfile b.pem b.pem"); }
}

#[test] fn refuses_what_it_should() {
    let (ca, leaf) = pair("x.example.com", Make::P256); let (c, k) = (ca.cert().unwrap(), ca.key.as_ref().unwrap()); let (l, lk) = (leaf.cert().unwrap(), leaf.key.as_ref().unwrap());
    let r = request(&Ask { ca: true, ..ask("sneaky.example.com") }, lk).unwrap(); let r1 = Req::read(&r).unwrap(); assert!(r1.x.ca);
    assert!(!Cert::read(&sign(&r1, 30, c, k, now()).unwrap()).unwrap().x.ca, "a request must not make itself a CA");
    let mut bent = r.clone(); let at = bent.windows(6).position(|w| w == b"sneaky").unwrap(); bent[at] = b'S'; let bent = Req::read(&bent).unwrap(); assert_eq!(bent.proven, Some(false)); assert!(sign(&bent, 30, c, k, now()).is_err());
    assert!(sign(&r1, 30, l, lk, now()).unwrap_err().contains("isn't allowed to sign")); assert!(sign(&r1, 30, c, lk, now()).is_err()); assert!(sign(&r1, 30, c, k, now() + 1000 * 86_400_000).unwrap_err().contains("expired"));
    let long = Cert::read(&sign(&r1, 5000, c, k, now()).unwrap()).unwrap(); assert_eq!(long.to, c.to, "can't outlive its signer");
    let new = Key::make(Make::P256).unwrap();
    for bad in [Ask { name: "".into(), org: "".into(), country: "".into(), ..ask("") }, Ask { country: "Canada".into(), ..ask("a") }, Ask { sans: "https://a.b".into(), ..ask("a") }, Ask { sans: "a_b!c".into(), ..ask("a") }, Ask { days: 0, ..ask("a") }, Ask { name: "x".repeat(65), ..ask("a") }] { assert!(certificate(&bad, &new, None, now()).is_err(), "{bad:?}"); }
    let far = Cert::read(&certificate(&Ask { days: 36_000, ..ask("far") }, &new, None, now()).unwrap()).unwrap(); assert!(date(far.to).starts_with("21"));
}

#[test] fn broken_files_never_crash() {
    let (ca, leaf) = pair("fuzz.example.com", Make::P256); let out = [Out { item: &leaf, chain: vec![ca.cert().unwrap().clone()] }];
    let mut seed = 7u64; let mut roll = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed as usize };
    let csr = request(&ask("f"), leaf.key.as_ref().unwrap()).unwrap();
    let files: Vec<Vec<u8>> = [Save::Pem, Save::Der, Save::P7b, Save::Jks, Save::Both, Save::Key].iter().map(|h| save(&out, *h, if *h == Save::Jks { "changeit" } else { "" }, now()).unwrap().to_vec()).chain([csr]).collect();
    for f in files { for _ in 0..3000 { let mut b = f.clone(); for _ in 0..1 + roll() % 4 { let i = roll() % b.len(); b[i] = roll() as u8; } if roll() % 3 == 0 { b.truncate(roll() % b.len()); } let _ = open(&b, None); } }
    for b in [&b""[..], b"0", b"\x30\x84\xff\xff\xff\xff", b"hello", b"-----BEGIN CERTIFICATE-----", &[0xfe, 0xed, 0xfe, 0xed], b"\xff\xfeA"] { assert!(open(b, None).is_err() || !open(b, None).unwrap().notes.is_empty()); }
}

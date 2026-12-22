#!/usr/bin/env python3
"""Generates tests/data/x509_cases.txt for x509_test.rs (generated_cases).

Run: python3 -I tests/data/gen_x509.py > tests/data/x509_cases.txt

One case per line, every chain leaf first:
  case <name> <expect> <host> <now> <root_count> <root_der_hex>... <chain_der_hex>... py=<ok|err>
<expect> follows the plan's rules ("ok" or an x509::Error variant). py= is what the
`cryptography` PolicyBuilder verifier says; it enforces extra CA/B Forum profile rules,
so it may disagree.
"""
import datetime
import sys

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec, padding, rsa
from cryptography.x509.oid import ExtendedKeyUsageOID, NameOID
from cryptography.x509.verification import PolicyBuilder, Store

UTC = datetime.timezone.utc
NOW = 1797897600
NB = datetime.datetime(2026, 1, 1, tzinfo=UTC)
NA = datetime.datetime(2028, 1, 1, tzinfo=UTC)
HOST = "test.example.com"


def ts(t):
    return datetime.datetime.fromtimestamp(t, UTC)


def name(cn):
    return x509.Name([x509.NameAttribute(NameOID.ORGANIZATION_NAME, "x509 test"),
                      x509.NameAttribute(NameOID.COMMON_NAME, cn)])


class Ent:
    def __init__(self, cn, key):
        self.cn, self.key, self.name = cn, key, name(cn)


def ku(**bits):
    allb = dict(digital_signature=False, content_commitment=False, key_encipherment=False,
                data_encipherment=False, key_agreement=False, key_cert_sign=False,
                crl_sign=False, encipher_only=False, decipher_only=False)
    allb.update(bits)
    return x509.KeyUsage(**allb)


CA_KU = ku(digital_signature=True, key_cert_sign=True, crl_sign=True)
SERVER = [ExtendedKeyUsageOID.SERVER_AUTH]


def cert(subj, issuer, *, ca=True, pathlen=None, bc=True, keyusage="default", eku=None,
         san=None, nb=NB, na=NA, hash_=hashes.SHA256(), pss=False, extra=(), subject_name=None):
    """subj is signed by issuer (an Ent). bc=False means no BasicConstraints."""
    b = (x509.CertificateBuilder()
         .subject_name(subject_name or subj.name).issuer_name(issuer.name)
         .public_key(subj.key.public_key()).serial_number(x509.random_serial_number())
         .not_valid_before(nb).not_valid_after(na)
         .add_extension(x509.SubjectKeyIdentifier.from_public_key(subj.key.public_key()), False)
         .add_extension(x509.AuthorityKeyIdentifier.from_issuer_public_key(issuer.key.public_key()), False))
    if bc:
        b = b.add_extension(x509.BasicConstraints(ca=ca, path_length=pathlen if ca else None), True)
    if keyusage == "default":
        keyusage = CA_KU if ca else ku(digital_signature=True, key_encipherment=True)
    if keyusage is not None:
        b = b.add_extension(keyusage, True)
    if eku is not None:
        b = b.add_extension(x509.ExtendedKeyUsage(eku), False)
    if san is not None:
        b = b.add_extension(x509.SubjectAlternativeName([x509.DNSName(n) for n in san]), False)
    for ext, crit in extra:
        b = b.add_extension(ext, crit)
    if pss:
        pad = padding.PSS(mgf=padding.MGF1(hash_), salt_length=hash_.digest_size)
        c = b.sign(issuer.key, hash_, rsa_padding=pad)
    else:
        c = b.sign(issuer.key, hash_)
    return c


def leaf_cert(subj, issuer, san=(HOST,), **kw):
    kw.setdefault("ca", False)
    kw.setdefault("eku", SERVER)
    return cert(subj, issuer, san=list(san) if san is not None else None, **kw)


def root_cert(r, **kw):
    return cert(r, r, **kw)


def der(c):
    return c if isinstance(c, bytes) else c.public_bytes(serialization.Encoding.DER)


def py_verify(host, roots, chain):
    try:
        import ipaddress
        try:
            sub = x509.IPAddress(ipaddress.ip_address(host))
        except ValueError:
            sub = x509.DNSName(host)
        loaded = [x509.load_der_x509_certificate(der(c)) for c in chain]
        store = Store([x509.load_der_x509_certificate(der(c)) for c in roots])
        v = PolicyBuilder().store(store).time(ts(NOW)).build_server_verifier(sub)
        v.verify(loaded[0], loaded[1:])
        return "ok"
    except Exception:
        return "err"


def case(name_, expect, host, roots, chain):
    parts = ["case", name_, expect, host, str(NOW), str(len(roots))]
    parts += [der(c).hex() for c in roots] + [der(c).hex() for c in chain]
    parts.append("py=" + py_verify(host, roots, chain))
    print(" ".join(parts))


def p256():
    return ec.generate_private_key(ec.SECP256R1())


def main():
    root_ec = Ent("Root EC P-384", ec.generate_private_key(ec.SECP384R1()))
    root_rsa = Ent("Root RSA 3072", rsa.generate_private_key(65537, 3072))
    int_ec = Ent("Intermediate EC P-256", p256())
    int_rsa = Ent("Intermediate RSA 2048", rsa.generate_private_key(65537, 2048))
    leaf_ec = Ent("leaf EC", p256())
    leaf_rsa = Ent("leaf RSA", rsa.generate_private_key(65537, 2048))

    R_EC = root_cert(root_ec, hash_=hashes.SHA384())
    R_RSA = root_cert(root_rsa)
    I_EC = cert(int_ec, root_ec, hash_=hashes.SHA384())
    I_RSA_RSA = cert(int_rsa, root_rsa)
    I_RSA_EC = cert(int_rsa, root_ec, hash_=hashes.SHA384())
    L_EC = leaf_cert(leaf_ec, int_ec)

    print("# Generated by tests/data/gen_x509.py; do not edit. now = %d" % NOW)

    # 1. Accepted chains.
    case("ec_chain", "ok", HOST, [R_EC], [L_EC, I_EC])
    case("rsa_chain", "ok", HOST, [R_RSA], [leaf_cert(leaf_rsa, int_rsa), I_RSA_RSA])
    case("mixed_chain", "ok", HOST, [R_EC], [leaf_cert(leaf_ec, int_rsa), I_RSA_EC])
    case("rsa_pss_leaf", "ok", HOST, [R_EC], [leaf_cert(leaf_ec, int_rsa, pss=True), I_RSA_EC])
    case("p384_root_sha256", "ok", HOST, [R_EC], [L_EC, cert(int_ec, root_ec, hash_=hashes.SHA256())])
    case("leaf_from_root", "ok", HOST, [R_EC], [leaf_cert(leaf_ec, root_ec, hash_=hashes.SHA384())])
    int_b = Ent("Intermediate B", p256())
    L_B = leaf_cert(leaf_ec, int_b)
    I_B = cert(int_b, int_ec)
    case("two_intermediates", "ok", HOST, [R_EC], [L_B, I_B, I_EC])
    case("out_of_order_extra", "ok", HOST, [R_EC], [L_B, I_EC, I_RSA_RSA, I_B])

    # 2. Hostname.
    chain = [L_EC, I_EC]
    case("host_exact", "ok", HOST, [R_EC], chain)
    case("host_upper", "ok", "TEST.Example.COM", [R_EC], chain)
    case("host_trailing_dot", "ok", HOST + ".", [R_EC], chain)
    wild = [leaf_cert(leaf_ec, int_ec, san=["*.example.com"]), I_EC]
    case("wildcard_one_label", "ok", "a.example.com", [R_EC], wild)
    case("wildcard_not_apex", "HostnameMismatch", "example.com", [R_EC], wild)
    case("wildcard_not_two_labels", "HostnameMismatch", "a.b.example.com", [R_EC], wild)
    case("wildcard_tld", "HostnameMismatch", "a.com", [R_EC],
         [leaf_cert(leaf_ec, int_ec, san=["*.com"]), I_EC])
    case("cn_only", "HostnameMismatch", HOST, [R_EC],
         [leaf_cert(leaf_ec, int_ec, san=None, subject_name=name(HOST)), I_EC])
    case("ip_host", "HostnameMismatch", "10.0.0.1", [R_EC],
         [leaf_cert(leaf_ec, int_ec, san=["10.0.0.1"]), I_EC])

    # 3. Validity.
    case("leaf_expired", "Expired", HOST, [R_EC], [leaf_cert(leaf_ec, int_ec, na=ts(NOW - 1)), I_EC])
    case("leaf_not_yet_valid", "NotYetValid", HOST, [R_EC],
         [leaf_cert(leaf_ec, int_ec, nb=ts(NOW + 1)), I_EC])
    case("intermediate_expired", "Expired", HOST, [R_EC],
         [L_EC, cert(int_ec, root_ec, na=ts(NOW - 1), hash_=hashes.SHA384())])
    case("root_expired", "Expired", HOST, [root_cert(root_ec, na=ts(NOW - 1), hash_=hashes.SHA384())],
         [L_EC, I_EC])

    # 4. CA rules.
    case("int_no_bc", "NotCa", HOST, [R_EC], [L_EC, cert(int_ec, root_ec, bc=False, keyusage=CA_KU)])
    case("int_ca_false", "NotCa", HOST, [R_EC], [L_EC, cert(int_ec, root_ec, ca=False, keyusage=CA_KU)])
    case("pathlen_zero", "PathLength", HOST, [R_EC], [L_B, I_B, cert(int_ec, root_ec, pathlen=0)])
    case("int_ku_no_certsign", "KeyUsage", HOST, [R_EC],
         [L_EC, cert(int_ec, root_ec, keyusage=ku(digital_signature=True))])
    case("leaf_ku_keyenc_only", "KeyUsage", HOST, [R_RSA],
         [leaf_cert(leaf_rsa, int_rsa, keyusage=ku(key_encipherment=True)), I_RSA_RSA])
    case("leaf_eku_client", "ExtKeyUsage", HOST, [R_EC],
         [leaf_cert(leaf_ec, int_ec, eku=[ExtendedKeyUsageOID.CLIENT_AUTH]), I_EC])
    case("int_eku_client", "ExtKeyUsage", HOST, [R_EC],
         [L_EC, cert(int_ec, root_ec, eku=[ExtendedKeyUsageOID.CLIENT_AUTH])])

    # 5. Signatures, roots and extensions.
    flipped = bytearray(der(L_EC))
    flipped[-1] ^= 0x01
    case("leaf_sig_flipped", "BadSignature", HOST, [R_EC], [bytes(flipped), I_EC])
    case("leaf_sha1", "UnsupportedAlgorithm", HOST, [R_RSA],
         [sha1_leaf(leaf_rsa, int_rsa), I_RSA_RSA])
    case("unknown_root", "UnknownIssuer", HOST, [R_RSA], [L_EC, I_EC])
    impostor = Ent(root_ec.cn, ec.generate_private_key(ec.SECP384R1()))
    case("same_subject_other_key", "UnknownIssuer", HOST, [root_cert(impostor)], [L_EC, I_EC])
    unk = x509.UnrecognizedExtension(x509.ObjectIdentifier("1.3.6.1.4.1.55555.1"), b"\x05\x00")
    case("leaf_unknown_critical", "UnknownCriticalExtension", HOST, [R_EC],
         [leaf_cert(leaf_ec, int_ec, extra=[(unk, True)]), I_EC])
    nc = x509.NameConstraints(permitted_subtrees=[x509.DNSName("example.com")], excluded_subtrees=None)
    case("int_name_constraints", "UnknownCriticalExtension", HOST, [R_EC],
         [L_EC, cert(int_ec, root_ec, extra=[(nc, True)], hash_=hashes.SHA384())])

    # 6. Path building.
    ra = Ent("Root A", p256())
    rb = Ent("Root B", p256())
    xi = Ent("Intermediate X", p256())
    RA, RB = root_cert(ra), root_cert(rb)
    B_BY_A = cert(rb, ra)
    X = cert(xi, rb)
    xchain = [leaf_cert(leaf_ec, xi), X, B_BY_A]
    case("cross_sign_store_a", "ok", HOST, [RA], xchain)
    case("cross_sign_store_b", "ok", HOST, [RB], xchain)
    for depth, expect in ((5, "ChainTooLong"), (4, "ok")):
        ents = [Ent("Deep %d" % i, p256()) for i in range(depth)]
        ints, up = [], root_ec
        for e in ents:
            ints.append(cert(e, up, hash_=hashes.SHA384() if up is root_ec else hashes.SHA256()))
            up = e
        case("deep_%d_intermediates" % depth, expect, HOST, [R_EC],
             [leaf_cert(leaf_ec, up)] + ints[::-1])


def sha1_leaf(subj, issuer):
    try:
        return leaf_cert(subj, issuer, hash_=hashes.SHA1())
    except Exception:
        # cryptography refused SHA-1: relabel a SHA-256 signature (OID last byte 0x0b -> 0x05).
        d = der(leaf_cert(subj, issuer))
        oid = bytes.fromhex("2a864886f70d01010b")
        assert d.count(oid) == 2
        return d.replace(oid, bytes.fromhex("2a864886f70d010105"))


if __name__ == "__main__":
    main()
    sys.stdout.flush()

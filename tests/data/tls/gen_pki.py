#!/usr/bin/env python3
"""Generates the test PKI in this folder (test-only keys, never used outside tests).

Run once: python3 -I tests/data/tls/gen_pki.py
EC P-256 root -> EC P-256 intermediate -> leaf_ec (P-256) and leaf_rsa (RSA-2048), SAN localhost,
valid 2026-01-01 to 2126-01-01. chain_*.pem is the leaf followed by the intermediate.
"""
import datetime
import os

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec, rsa
from cryptography.x509.oid import ExtendedKeyUsageOID, NameOID

HERE = os.path.dirname(os.path.abspath(__file__))
UTC = datetime.timezone.utc
NB = datetime.datetime(2026, 1, 1, tzinfo=UTC)
NA = datetime.datetime(2126, 1, 1, tzinfo=UTC)


def name(cn):
    return x509.Name([x509.NameAttribute(NameOID.ORGANIZATION_NAME, "AIS TLS test"),
                      x509.NameAttribute(NameOID.COMMON_NAME, cn)])


def ku(ca):
    return x509.KeyUsage(digital_signature=True, content_commitment=False, key_encipherment=False,
                         data_encipherment=False, key_agreement=False, key_cert_sign=ca, crl_sign=ca,
                         encipher_only=False, decipher_only=False)


def cert(cn, key, issuer_cn, issuer_key, ca, pathlen=None):
    b = (x509.CertificateBuilder()
         .subject_name(name(cn)).issuer_name(name(issuer_cn))
         .public_key(key.public_key()).serial_number(x509.random_serial_number())
         .not_valid_before(NB).not_valid_after(NA)
         .add_extension(x509.SubjectKeyIdentifier.from_public_key(key.public_key()), False)
         .add_extension(x509.AuthorityKeyIdentifier.from_issuer_public_key(issuer_key.public_key()), False)
         .add_extension(x509.BasicConstraints(ca=ca, path_length=pathlen if ca else None), True)
         .add_extension(ku(ca), True))
    if not ca:
        b = (b.add_extension(x509.ExtendedKeyUsage([ExtendedKeyUsageOID.SERVER_AUTH]), False)
             .add_extension(x509.SubjectAlternativeName([x509.DNSName("localhost")]), False))
    return b.sign(issuer_key, hashes.SHA256())


def write(fname, data):
    with open(os.path.join(HERE, fname), "wb") as f:
        f.write(data)


def pem(c):
    return c.public_bytes(serialization.Encoding.PEM)


def key_pem(k):
    return k.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8,
                           serialization.NoEncryption())


root_key = ec.generate_private_key(ec.SECP256R1())
inter_key = ec.generate_private_key(ec.SECP256R1())
root = cert("AIS test root", root_key, "AIS test root", root_key, True)
inter = cert("AIS test intermediate", inter_key, "AIS test root", root_key, True, pathlen=0)
write("root.der", root.public_bytes(serialization.Encoding.DER))
write("intermediate.pem", pem(inter))
for kind, key in (("ec", ec.generate_private_key(ec.SECP256R1())),
                  ("rsa", rsa.generate_private_key(public_exponent=65537, key_size=2048))):
    leaf = cert("localhost", key, "AIS test intermediate", inter_key, False)
    write(f"leaf_{kind}.pem", pem(leaf))
    write(f"leaf_{kind}.key", key_pem(key))
    write(f"chain_{kind}.pem", pem(leaf) + pem(inter))

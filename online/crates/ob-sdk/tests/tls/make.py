# Test certificates for crates/ob-sdk/tests/tls: a CA, a server certificate it signed for 127.0.0.1,
# and a stranger that signed itself. Valid 2020-01-01 to 2120-01-01, so a slow clock can't break them.
import datetime, ipaddress, sys
from cryptography import x509
from cryptography.x509.oid import NameOID, ExtendedKeyUsageOID
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec

out = sys.argv[1]
start = datetime.datetime(2020, 1, 1, tzinfo=datetime.timezone.utc)
end = datetime.datetime(2120, 1, 1, tzinfo=datetime.timezone.utc)

def key():
    return ec.generate_private_key(ec.SECP256R1())

def name(cn):
    return x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, cn)])

def save_key(k, path):
    with open(path, "wb") as f:
        f.write(k.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption()))

def save_cert(c, path):
    with open(path, "wb") as f:
        f.write(c.public_bytes(serialization.Encoding.PEM))

def usage(sign_certs):
    return x509.KeyUsage(digital_signature=not sign_certs, content_commitment=False, key_encipherment=False,
        data_encipherment=False, key_agreement=False, key_cert_sign=sign_certs, crl_sign=sign_certs,
        encipher_only=False, decipher_only=False)

def leaf(subject_key, issuer_name, issuer_key, serial):
    return (x509.CertificateBuilder()
        .subject_name(name("127.0.0.1")).issuer_name(issuer_name)
        .public_key(subject_key.public_key()).serial_number(serial)
        .not_valid_before(start).not_valid_after(end)
        .add_extension(x509.BasicConstraints(ca=False, path_length=None), critical=True)
        .add_extension(usage(False), critical=True)
        .add_extension(x509.ExtendedKeyUsage([ExtendedKeyUsageOID.SERVER_AUTH]), critical=False)
        .add_extension(x509.SubjectAlternativeName([x509.IPAddress(ipaddress.ip_address("127.0.0.1"))]), critical=False)
        .sign(issuer_key, hashes.SHA256()))

ca_key = key()
ca = (x509.CertificateBuilder()
    .subject_name(name("OpenBoard Online test CA")).issuer_name(name("OpenBoard Online test CA"))
    .public_key(ca_key.public_key()).serial_number(1)
    .not_valid_before(start).not_valid_after(end)
    .add_extension(x509.BasicConstraints(ca=True, path_length=0), critical=True)
    .add_extension(usage(True), critical=True)
    .sign(ca_key, hashes.SHA256()))
save_cert(ca, f"{out}/ca.pem")

server_key = key()
save_key(server_key, f"{out}/server-key.pem")
save_cert(leaf(server_key, ca.subject, ca_key, 2), f"{out}/server.pem")

stranger_key = key()
save_key(stranger_key, f"{out}/stranger-key.pem")
save_cert(leaf(stranger_key, name("127.0.0.1"), stranger_key, 3), f"{out}/stranger.pem")

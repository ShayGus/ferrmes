"""Ephemeral TLS peers for channel recordings. All connections stay on loopback."""
from contextlib import contextmanager
from datetime import datetime, timedelta, timezone
import ipaddress
from pathlib import Path
import socketserver
import ssl
import tempfile
import threading

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import rsa
from cryptography.x509.oid import ExtendedKeyUsageOID, NameOID


def self_signed(cert_path=None):
    """Write only the public certificate if a test needs a private trust store."""
    key = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    subject = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "localhost")])
    now = datetime.now(timezone.utc)
    cert = (x509.CertificateBuilder().subject_name(subject).issuer_name(subject)
            .serial_number(1).public_key(key.public_key())
            .not_valid_before(now - timedelta(minutes=1)).not_valid_after(now + timedelta(days=1))
            .add_extension(x509.SubjectAlternativeName([x509.DNSName("localhost")]), critical=False)
            .sign(key, hashes.SHA256()))
    public = cert.public_bytes(serialization.Encoding.PEM)
    if cert_path is not None:
        cert_path.write_bytes(public)
    return _context(key, public)


def _context(key, public):
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    scratch = Path(__file__).resolve().parents[1] / "target" / "channel-kit" / "tmp"
    scratch.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=scratch) as bundle:
        bundle.write(public)
        bundle.write(key.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8,
                                       serialization.NoEncryption()))
        bundle.flush()
        context.load_cert_chain(bundle.name)
    return context


def _authority(name, now):
    key = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    subject = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, name)])
    usage = x509.KeyUsage(digital_signature=True, content_commitment=False, key_encipherment=False,
                          data_encipherment=False, key_agreement=False, key_cert_sign=True,
                          crl_sign=True, encipher_only=False, decipher_only=False)
    cert = (x509.CertificateBuilder().subject_name(subject).issuer_name(subject)
            .serial_number(1).public_key(key.public_key())
            .not_valid_before(now - timedelta(days=5)).not_valid_after(now + timedelta(days=5))
            .add_extension(x509.BasicConstraints(ca=True, path_length=0), critical=True)
            .add_extension(usage, critical=True)
            .add_extension(x509.SubjectKeyIdentifier.from_public_key(key.public_key()), critical=False)
            .sign(key, hashes.SHA256()))
    return cert, key


def test_context(case, trust):
    """Serve one synthetic chain. The given public root belongs only to this test."""
    if case not in {"self_signed", "chain", "missing_issuer", "expired", "future",
                    "hostname", "bad_purpose", "bad_signature", "critical_extension", "valid"}:
        raise ValueError(case)
    now = datetime.now(timezone.utc)
    root, signer = _authority("Local root", now)
    trust.write_bytes(root.public_bytes(serialization.Encoding.PEM))
    if case == "self_signed":
        return self_signed()
    if case in {"chain", "missing_issuer"}:
        root, signer = _authority("Other root", now)
    key = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    subject = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "localhost")])
    names = [x509.DNSName("localhost")]
    if case != "hostname":
        names.append(x509.IPAddress(ipaddress.ip_address("127.0.0.1")))
    start = 1 if case == "future" else -2
    end = -1 if case == "expired" else 2
    purpose = (ExtendedKeyUsageOID.CLIENT_AUTH if case == "bad_purpose"
               else ExtendedKeyUsageOID.SERVER_AUTH)
    cert = (x509.CertificateBuilder().subject_name(subject).issuer_name(root.subject)
            .serial_number(2).public_key(key.public_key())
            .not_valid_before(now + timedelta(days=start)).not_valid_after(now + timedelta(days=end))
            .add_extension(x509.BasicConstraints(ca=False, path_length=None), critical=True)
            .add_extension(x509.AuthorityKeyIdentifier.from_issuer_public_key(signer.public_key()),
                           critical=False)
            .add_extension(x509.SubjectAlternativeName(names), critical=False)
            .add_extension(x509.ExtendedKeyUsage([purpose]), critical=False))
    if case == "critical_extension":
        extension = x509.UnrecognizedExtension(x509.ObjectIdentifier("1.2.3.4.5"), bytes([5, 0]))
        cert = cert.add_extension(extension, critical=True)
    signing_key = key if case == "bad_signature" else signer
    public = cert.sign(signing_key, hashes.SHA256()).public_bytes(serialization.Encoding.PEM)
    if case == "chain":
        public += root.public_bytes(serialization.Encoding.PEM)
    return _context(key, public)


@contextmanager
def rejecting_server(cert_path=None, *, context=None):
    """Count attempts, and fail the recording if a client accepted the certificate."""
    if context is None:
        context = self_signed(cert_path)
    accepted = []

    class Peer(socketserver.BaseRequestHandler):
        def handle(self):
            self.server.attempts += 1
            self.request.settimeout(5)
            try:
                with context.wrap_socket(self.request, server_side=True):
                    accepted.append(True)
            except (ssl.SSLError, ConnectionResetError, BrokenPipeError):
                pass

    with socketserver.TCPServer(("127.0.0.1", 0), Peer) as server:
        server.port = server.server_address[1]
        server.attempts = 0
        worker = threading.Thread(target=server.serve_forever, kwargs={"poll_interval": 0.01})
        worker.start()
        try:
            yield server
        finally:
            server.shutdown()
            worker.join()
    assert not accepted, "test client accepted an invalid certificate"

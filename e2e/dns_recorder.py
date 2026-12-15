#!/usr/bin/env python3
"""Minimal DNS recorder for the Linux namespace offline test (0.6.0 E6.5).

Listens on UDP and TCP (default 127.0.0.1:53), writes every queried QNAME
(lowercase, without trailing dot) to an output file, and replies NXDOMAIN
(RCODE=3) so no lookup leaves the loopback namespace.

Self-test (runs anywhere, no root or port 53 required):
    python3 -I e2e/dns_recorder.py --self-test
"""

from __future__ import annotations

import argparse
import pathlib
import socket
import struct
import sys
import tempfile
import threading
import time


def parse_qname(packet: bytes) -> str:
    """Extracts the first question QNAME from a DNS wire packet."""
    if len(packet) < 12:
        return ""
    qdcount = struct.unpack("!H", packet[4:6])[0]
    if qdcount < 1:
        return ""
    pos = 12
    labels: list[str] = []
    jumped = 0
    while pos < len(packet):
        length = packet[pos]
        if length == 0:
            break
        if (length & 0xC0) == 0xC0:
            if pos + 1 >= len(packet) or jumped > 8:
                break
            pos = ((length & 0x3F) << 8) | packet[pos + 1]
            jumped += 1
            continue
        pos += 1
        end = pos + length
        if end > len(packet):
            break
        labels.append(packet[pos:end].decode("ascii", errors="replace").lower())
        pos = end
    return ".".join(labels)


def nxdomain_reply(query: bytes) -> bytes:
    """Builds a minimal DNS NXDOMAIN response echoing the query header and question."""
    if len(query) < 12:
        return b""
    txid = query[0:2]
    req_flags = struct.unpack("!H", query[2:4])[0]
    rd = req_flags & 0x0100
    # QR=1 (0x8000), RD copied, RA=1 (0x0080), RCODE=3 NXDOMAIN.
    resp_flags = 0x8000 | rd | 0x0080 | 0x0003
    qdcount = struct.unpack("!H", query[4:6])[0]
    # Echo the raw question section when qdcount == 1.
    question = b""
    if qdcount >= 1:
        pos = 12
        while pos < len(query):
            n = query[pos]
            pos += 1
            if n == 0:
                break
            if (n & 0xC0) == 0xC0:
                pos += 1
                break
            pos += n
        # Include QTYPE (2) + QCLASS (2)
        if pos + 4 <= len(query):
            question = query[12 : pos + 4]
        else:
            qdcount = 0
    header = txid + struct.pack("!HHHHH", resp_flags, 1 if question else 0, 0, 0, 0)
    return header + question


def build_query(name: str, txid: int = 0x1234) -> bytes:
    """Builds a standard A-record DNS query packet for testing."""
    qname = b"".join(bytes([len(part)]) + part.encode("ascii") for part in name.strip(".").split(".") if part) + b"\x00"
    header = struct.pack("!HHHHHH", txid, 0x0100, 1, 0, 0, 0)
    return header + qname + struct.pack("!HH", 1, 1)


class DnsRecorder:
    """UDP + TCP DNS recorder that answers NXDOMAIN to every query."""

    def __init__(self, host: str, port: int, log_path: pathlib.Path) -> None:
        self.host = host
        self.port = port
        self.log_path = log_path
        self._lock = threading.Lock()
        self._stop = threading.Event()
        self._udp = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self._udp.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        self._udp.bind((host, port))
        self._udp.settimeout(0.2)
        self.bound_port = self._udp.getsockname()[1]

        self._tcp = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self._tcp.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        self._tcp.bind((host, self.bound_port))
        self._tcp.listen(16)
        self._tcp.settimeout(0.2)

        self._threads: list[threading.Thread] = []

    def _record(self, qname: str) -> None:
        if not qname:
            return
        with self._lock:
            with self.log_path.open("a", encoding="utf-8") as f:
                f.write(qname + "\n")
                f.flush()

    def _serve_udp(self) -> None:
        while not self._stop.is_set():
            try:
                data, addr = self._udp.recvfrom(4096)
            except TimeoutError:
                continue
            except OSError:
                break
            self._record(parse_qname(data))
            reply = nxdomain_reply(data)
            if reply:
                try:
                    self._udp.sendto(reply, addr)
                except OSError:
                    pass

    def _serve_tcp_conn(self, conn: socket.socket) -> None:
        with conn:
            conn.settimeout(2.0)
            try:
                hdr = conn.recv(2)
                if len(hdr) < 2:
                    return
                size = struct.unpack("!H", hdr)[0]
                buf = bytearray()
                while len(buf) < size:
                    chunk = conn.recv(size - len(buf))
                    if not chunk:
                        return
                    buf.extend(chunk)
                data = bytes(buf)
                self._record(parse_qname(data))
                reply = nxdomain_reply(data)
                if reply:
                    conn.sendall(struct.pack("!H", len(reply)) + reply)
            except OSError:
                return

    def _serve_tcp(self) -> None:
        while not self._stop.is_set():
            try:
                conn, _ = self._tcp.accept()
            except TimeoutError:
                continue
            except OSError:
                break
            threading.Thread(target=self._serve_tcp_conn, args=(conn,), daemon=True).start()

    def start(self) -> None:
        self._threads = [
            threading.Thread(target=self._serve_udp, daemon=True),
            threading.Thread(target=self._serve_tcp, daemon=True),
        ]
        for t in self._threads:
            t.start()

    def stop(self) -> None:
        self._stop.set()
        for s in (self._udp, self._tcp):
            try:
                s.close()
            except OSError:
                pass
        for t in self._threads:
            t.join(timeout=1.0)


def self_test() -> int:
    with tempfile.TemporaryDirectory() as tmp:
        log_path = pathlib.Path(tmp) / "queries.txt"
        rec = DnsRecorder("127.0.0.1", 0, log_path)
        rec.start()
        try:
            port = rec.bound_port
            # UDP query
            pkt = build_query("leak.example.test", txid=0xABCD)
            with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
                s.settimeout(2.0)
                s.sendto(pkt, ("127.0.0.1", port))
                resp, _ = s.recvfrom(4096)
            assert resp[0:2] == b"\xab\xcd", resp
            assert (struct.unpack("!H", resp[2:4])[0] & 0x000F) == 3, "expected NXDOMAIN (RCODE=3)"

            # TCP query
            pkt_tcp = build_query("tcp-leak.example.test", txid=0x1122)
            with socket.create_connection(("127.0.0.1", port), timeout=2.0) as c:
                c.sendall(struct.pack("!H", len(pkt_tcp)) + pkt_tcp)
                rlen = struct.unpack("!H", c.recv(2))[0]
                tresp = c.recv(rlen)
            assert tresp[0:2] == b"\x11\x22", tresp
            assert (struct.unpack("!H", tresp[2:4])[0] & 0x000F) == 3, "expected TCP NXDOMAIN"

            # Wait briefly for file flush
            deadline = time.time() + 2.0
            lines: list[str] = []
            while time.time() < deadline:
                if log_path.exists():
                    lines = [ln.strip() for ln in log_path.read_text(encoding="utf-8").splitlines() if ln.strip()]
                    if len(lines) >= 2:
                        break
                time.sleep(0.05)
            assert lines == ["leak.example.test", "tcp-leak.example.test"], f"recorded {lines!r}"
        finally:
            rec.stop()
    print("dns_recorder self-test passed")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Record DNS queries and answer NXDOMAIN.")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=53)
    parser.add_argument("--log", type=pathlib.Path, default=None)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()

    if args.self_test:
        return self_test()
    if args.log is None:
        parser.error("--log is required unless --self-test is given")

    args.log.parent.mkdir(parents=True, exist_ok=True)
    args.log.write_text("", encoding="utf-8")
    rec = DnsRecorder(args.host, args.port, args.log)
    rec.start()
    try:
        while True:
            time.sleep(1.0)
    except KeyboardInterrupt:
        pass
    finally:
        rec.stop()
    return 0


if __name__ == "__main__":
    sys.exit(main())

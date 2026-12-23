#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""A second implementation of sealed sites, to check the first one with.

Written from docs/architecture/tur-network-private-data.md, sections 5 and 6,
and not from the Rust code. It uses the Python standard library only. That has
no ChaCha20-Poly1305 and no Ed25519, so both are written out here, from
RFC 8439 and RFC 8032. They are slow, and they do not run in constant time:
this program must never see a key that protects anything.

    python3 sealing_reference.py            checks itself, prints the vectors
    python3 sealing_reference.py --check    checks itself and nothing else

The vectors are kept in sealing.json next to this file. The Rust test
`sealing_vectors_match_the_independent_reference` reproduces them.
"""

import hashlib
import hmac
import json
import struct
import sys

# ----- RFC 8439: ChaCha20 and Poly1305 -----------------------------------

MASK = 0xFFFFFFFF


def quarter_round(s, a, b, c, d):
    s[a] = (s[a] + s[b]) & MASK
    x = s[d] ^ s[a]
    s[d] = ((x << 16) | (x >> 16)) & MASK
    s[c] = (s[c] + s[d]) & MASK
    x = s[b] ^ s[c]
    s[b] = ((x << 12) | (x >> 20)) & MASK
    s[a] = (s[a] + s[b]) & MASK
    x = s[d] ^ s[a]
    s[d] = ((x << 8) | (x >> 24)) & MASK
    s[c] = (s[c] + s[d]) & MASK
    x = s[b] ^ s[c]
    s[b] = ((x << 7) | (x >> 25)) & MASK


def chacha20_block(key, counter, nonce):
    start = list(
        struct.unpack("<4I", b"expand 32-byte k")
        + struct.unpack("<8I", key)
        + (counter,)
        + struct.unpack("<3I", nonce)
    )
    s = list(start)
    for _ in range(10):
        quarter_round(s, 0, 4, 8, 12)
        quarter_round(s, 1, 5, 9, 13)
        quarter_round(s, 2, 6, 10, 14)
        quarter_round(s, 3, 7, 11, 15)
        quarter_round(s, 0, 5, 10, 15)
        quarter_round(s, 1, 6, 11, 12)
        quarter_round(s, 2, 7, 8, 13)
        quarter_round(s, 3, 4, 9, 14)
    return struct.pack("<16I", *((x + y) & MASK for x, y in zip(s, start)))


def chacha20(key, counter, nonce, data):
    out = bytearray()
    for start in range(0, len(data), 64):
        block = data[start : start + 64]
        stream = chacha20_block(key, counter + start // 64, nonce)
        out += bytes(x ^ y for x, y in zip(block, stream))
    return bytes(out)


def poly1305(key, message):
    r = int.from_bytes(key[:16], "little") & 0x0FFFFFFC0FFFFFFC0FFFFFFC0FFFFFFF
    s = int.from_bytes(key[16:], "little")
    p = (1 << 130) - 5
    total = 0
    for start in range(0, len(message), 16):
        block = message[start : start + 16] + b"\x01"
        total = (total + int.from_bytes(block, "little")) * r % p
    return ((total + s) & ((1 << 128) - 1)).to_bytes(16, "little")


def pad16(data):
    return b"\x00" * (-len(data) % 16)


def aead_seal(key, nonce, aad, plaintext):
    one_time = chacha20_block(key, 0, nonce)[:32]
    ciphertext = chacha20(key, 1, nonce, plaintext)
    mac = aad + pad16(aad) + ciphertext + pad16(ciphertext)
    mac += struct.pack("<QQ", len(aad), len(ciphertext))
    return ciphertext + poly1305(one_time, mac)


# ----- RFC 5869: HKDF-SHA-256 --------------------------------------------


def hkdf_extract(salt, ikm):
    return hmac.new(salt or b"\x00" * 32, ikm, hashlib.sha256).digest()


def hkdf_expand(prk, info, length):
    out, last, number = b"", b"", 1
    while len(out) < length:
        last = hmac.new(prk, last + info + bytes([number]), hashlib.sha256).digest()
        out += last
        number += 1
    return out[:length]


# ----- RFC 8032: the public key for an Ed25519 seed ----------------------

P = 2**255 - 19
D = -121665 * pow(121666, P - 2, P) % P


def ed_add(one, two):
    x1, y1, z1, t1 = one
    x2, y2, z2, t2 = two
    a = (y1 - x1) * (y2 - x2) % P
    b = (y1 + x1) * (y2 + x2) % P
    c = 2 * t1 * t2 * D % P
    d = 2 * z1 * z2 % P
    e, f, g, h = b - a, d - c, d + c, b + a
    return e * f % P, g * h % P, f * g % P, e * h % P


def ed25519_public(seed):
    scalar = int.from_bytes(hashlib.sha512(seed).digest()[:32], "little")
    scalar = scalar & ((1 << 254) - 8) | (1 << 254)
    y = 4 * pow(5, P - 2, P) % P
    square = (y * y - 1) * pow(D * y * y + 1, P - 2, P) % P
    x = pow(square, (P + 3) // 8, P)
    if (x * x - square) % P:
        x = x * pow(2, (P - 1) // 4, P) % P
    if x & 1:
        x = P - x
    point, total = (x, y, 1, x * y % P), (0, 1, 1, 0)
    while scalar:
        if scalar & 1:
            total = ed_add(total, point)
        point = ed_add(point, point)
        scalar >>= 1
    inverse = pow(total[2], P - 2, P)
    x, y = total[0] * inverse % P, total[1] * inverse % P
    return (y | (x & 1) << 255).to_bytes(32, "little")


# ----- The text forms of the crate: lowercase base32 without padding -----


def base32(data):
    digits = "abcdefghijklmnopqrstuvwxyz234567"
    bits = "".join(f"{byte:08b}" for byte in data)
    bits += "0" * (-len(bits) % 5)
    return "".join(digits[int(bits[i : i + 5], 2)] for i in range(0, len(bits), 5))


def content_id_bytes(blob):
    return b"\x01" + hashlib.sha256(blob).digest()


def content_id(blob):
    return "b" + base32(content_id_bytes(blob))


# ----- Section 5: derivations, padding, encryption -----------------------

CHUNK = 262144
HEAD = 16384
NO_NONCE = b"\x00" * 12


def be32(number):
    return struct.pack(">I", number)


def be64(number):
    return struct.pack(">Q", number)


def pad_len(n):
    assert 1 <= n <= CHUNK
    m = max(n, 4096)
    e = m.bit_length() - 1
    s = (e.bit_length() - 1) + 1
    mask = 2 ** (e - s) - 1
    return (m + mask) & ~mask


def seal_chunk(site_seed, gen, piece):
    """Returns the blob and its key."""
    prk = hkdf_extract(b"tur-network/seal/1/site", site_seed)
    p = piece + b"\x00" * (pad_len(len(piece)) - len(piece))
    info = b"chunk-key" + b"\x00" + gen + be32(len(p)) + hashlib.sha256(p).digest()
    key = hkdf_expand(prk, info, 32)
    return aead_seal(key, NO_NONCE, b"tur-network/seal/1/chunk", p), key


def epoch_keys(read_key, site, epoch):
    """Returns the pseudorandom key of the epoch, commit and K_salt."""
    prk = hkdf_extract(b"tur-network/seal/1/epoch", read_key)
    commit = hkdf_expand(prk, b"commit" + b"\x00" + site + be64(epoch), 32)
    k_salt = hkdf_expand(prk, b"head-salt" + b"\x00" + site + be64(epoch), 32)
    return prk, commit, k_salt


def seal_head(read_key, site, epoch, seq, text):
    """Returns the blob, its salt and its key."""
    prk, _, k_salt = epoch_keys(read_key, site, epoch)
    p_head = be32(len(text)) + text
    p_head += b"\x00" * (HEAD - 32 - 16 - len(p_head))
    salt = hmac.new(k_salt, be64(seq) + p_head, hashlib.sha256).digest()
    info = b"head-key" + b"\x00" + site + be64(epoch) + be64(seq) + salt
    key = hkdf_expand(prk, info, 32)
    aad = b"tur-network/seal/1/head" + b"\x00" + site + be64(epoch) + be64(seq)
    return salt + aead_seal(key, NO_NONCE, aad, p_head), salt, key


# ----- Section 6: formats ------------------------------------------------


def compact(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=False).encode()


def pieces(data):
    return [data[i : i + CHUNK] for i in range(0, len(data), CHUNK)]


def read_text(site, epoch, key):
    start = b"\x01" + site + be64(epoch) + key
    check = hashlib.sha256(b"tur-network/seal/1/read-text" + b"\x00" + start)
    return "tur-read:" + base32(start + check.digest()[:2])


def version(seed, gen, read_key, epoch, seq, title, files):
    """Seals a version of a site. `files` are (path, media type, bytes)."""
    site = ed25519_public(seed)
    blobs, chunks, entries = {}, [], []
    memory = {}

    def seal(piece):
        # The same input gives the same output; this only saves time.
        if piece not in memory:
            memory[piece] = seal_chunk(seed, gen, piece)
        blob, key = memory[piece]
        blobs[content_id_bytes(blob)] = (content_id(blob), len(blob))
        return [content_id(blob), key.hex()]

    for path, media_type, data in sorted(files, key=lambda file: file[0].encode()):
        named = [seal(piece) for piece in pieces(data)]
        chunks += named
        entries.append(
            {"path": path, "size": len(data), "media_type": media_type, "chunks": named}
        )
    manifest = compact({"v": 1, "kind": "sealed-manifest", "files": entries})
    manifest_chunks = [seal(piece) for piece in pieces(manifest)]
    ordered = [list(blobs[name]) for name in sorted(blobs)]
    lists = [
        compact({"v": 1, "kind": "sealed-list", "blobs": ordered[i : i + 8192]})
        for i in range(0, len(ordered), 8192)
    ]
    head_text = compact(
        {
            "v": 1,
            "kind": "sealed-head",
            "site": "s" + base32(site),
            "seq": seq,
            "epoch": epoch,
            "gen": gen.hex(),
            "title": title,
            "manifest": {"size": len(manifest), "chunks": manifest_chunks},
        }
    )
    head, salt, head_key = seal_head(read_key, site, epoch, seq, head_text)
    root = compact(
        {
            "v": 1,
            "kind": "sealed-root",
            "head": content_id(head),
            "lists": [content_id(text) for text in lists],
            "wraps": None,
        }
    )
    return {
        "gen": gen.hex(),
        "read_key": read_key.hex(),
        "epoch": epoch,
        "seq": seq,
        "title": title,
        "commit": epoch_keys(read_key, site, epoch)[1].hex(),
        "manifest_sha256": hashlib.sha256(manifest).hexdigest(),
        "manifest_size": len(manifest),
        "manifest_chunks": manifest_chunks,
        "file_chunks": chunks,
        "lists": [text.decode() for text in lists],
        "list_ids": [content_id(text) for text in lists],
        "head_text": head_text.decode(),
        "head_salt": salt.hex(),
        "head_key": head_key.hex(),
        "head_id": content_id(head),
        "root": root.decode(),
        "root_id": content_id(root),
    }


# ----- The published vectors ---------------------------------------------


def check():
    h = bytes.fromhex
    # RFC 8439, 2.3.2, 2.4.2, 2.5.2 and 2.8.2.
    key = bytes(range(32))
    block = chacha20_block(key, 1, h("000000090000004a00000000"))
    assert block == h(
        "10f1e7e4d13b5915500fdd1fa32071c4c7d1f4c733c068030422aa9ac3d46c4e"
        "d2826446079faa0914c2d705d98b02a2b5129cd1de164eb9cbd083e8a2503c4e"
    )
    text = (
        b"Ladies and Gentlemen of the class of '99: If I could offer you "
        b"only one tip for the future, sunscreen would be it."
    )
    sealed = chacha20(key, 1, h("000000000000004a00000000"), text)
    assert sealed[:16] == h("6e2e359a2568f98041ba0728dd0d6981")
    assert sealed[-2:] == h("874d")
    tag = poly1305(
        h("85d6be7857556d337f4452fe42d506a80103808afb0db2fd4abff6af4149f51b"),
        b"Cryptographic Forum Research Group",
    )
    assert tag == h("a8061dc1305136c6c22b8baf0c0127a9")
    sealed = aead_seal(
        bytes(range(0x80, 0xA0)),
        h("070000004041424344454647"),
        h("50515253c0c1c2c3c4c5c6c7"),
        text,
    )
    assert sealed == h(
        "d31a8d34648e60db7b86afbc53ef7ec2a4aded51296e08fea9e2b5a736ee62d6"
        "3dbea45e8ca9671282fafb69da92728b1a71de0a9e060b2905d6a5b67ecd3b36"
        "92ddbd7f2d778b8c9803aee328091b58fab324e4fad675945585808b4831d7bc"
        "3ff4def08e4b7a9de576d26586cec64b6116"
        "1ae10b594f09e26a7e902ecbd0600691"
    )
    # RFC 5869, A.1, A.2 and A.3.
    prk = hkdf_extract(bytes(range(13)), b"\x0b" * 22)
    assert prk == h("077709362c2e32df0ddc3f0dc47bba6390b6c73bb50f9c3122ec844ad7c2b3e5")
    assert hkdf_expand(prk, bytes(range(0xF0, 0xFA)), 42) == h(
        "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf"
        "34007208d5b887185865"
    )
    prk = hkdf_extract(bytes(range(0x60, 0xB0)), bytes(range(0x50)))
    assert hkdf_expand(prk, bytes(range(0xB0, 0x100)), 82) == h(
        "b11e398dc80327a1c8e7f78c596a49344f012eda2d4efad8a050cc4c19afa97c"
        "59045a99cac7827271cb41c65e590e09da3275600c2f09b8367793a9aca3db71"
        "cc30c58179ec3e87c14c01d5c1f3434f1d87"
    )
    prk = hkdf_extract(b"", b"\x0b" * 22)
    assert hkdf_expand(prk, b"", 42) == h(
        "8da4e775a563c18f715f802a063c5a31b8a11f5c5ee1879ec3454e5f3c738d2d"
        "9d201395faa4b61a96c8"
    )
    # RFC 8032, 7.1, test 1.
    seed = h("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
    public = h("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a")
    assert ed25519_public(seed) == public
    # Section 5.3: an output of 32 bytes is one HMAC.
    one = hmac.new(prk, b"info" + b"\x01", hashlib.sha256).digest()
    assert hkdf_expand(prk, b"info", 32) == one
    # Section 5.5.
    lengths = sorted({pad_len(n) for n in range(1, CHUNK + 1)})
    assert len(lengths) == 129 and lengths[0] == 4096 and lengths[-1] == CHUNK
    assert all(n <= pad_len(n) for n in range(1, CHUNK + 1))
    assert all(pad_len(n) == n for n in lengths)


def content(size, salt):
    """Bytes that a test in any language can make: (i * i + salt) mod 251."""
    return bytes((i * i + salt) % 251 for i in range(size))


def main():
    check()
    if sys.argv[1:] == ["--check"]:
        print("RFC 8439, RFC 5869 and RFC 8032 vectors: all match")
        return
    seed = bytes(range(1, 33))
    gen = bytes(range(0xA0, 0xB0))
    key = bytes(range(0x40, 0x60))
    sizes = [
        ("a/empty.txt", "text/plain", 0, 0),
        ("b/one.txt", "text/plain", 1, 7),
        ("b/page.html", "text/html", 4095, 1),
        ("b/page2.html", "text/html", 4096, 1),
        ("b/page3.html", "text/html", 4097, 1),
        ("c/full.bin", "application/octet-stream", CHUNK, 3),
        ("c/full-and-one.bin", "application/octet-stream", CHUNK + 1, 3),
        ("\u00e9.png", "image/png", 70000, 5),
    ]
    files = [(path, kind, content(size, salt)) for path, kind, size, salt in sizes]
    small = [("a.txt", "text/plain", b"hello")]
    paths = [f"{i:04}" + "x" * 246 + "/" + "y" * 200 for i in range(600)]
    wide = [(path, "application/octet-stream", b"") for path in paths]
    chunk, chunk_key = seal_chunk(seed, gen, b"hello")
    lengths = sorted({pad_len(n) for n in range(1, CHUNK + 1)})
    site = ed25519_public(seed)
    edges = sorted(
        {1, 2, 4095, CHUNK - 1, CHUNK}
        | {n + more for n in lengths for more in (0, 1) if n + more <= CHUNK}
    )
    document = {
        "comment": "Printed by sealing_reference.py. Do not edit.",
        "site_seed": seed.hex(),
        "site": "s" + base32(site),
        "pad_lengths": lengths,
        "pad_edges": [[n, pad_len(n)] for n in edges],
        "small_chunk": {
            "plaintext": b"hello".hex(),
            "key": chunk_key.hex(),
            "blob": chunk.hex(),
            "id": content_id(chunk),
        },
        "other_site_chunk": {
            "site_seed": bytes(range(2, 34)).hex(),
            "id": content_id(seal_chunk(bytes(range(2, 34)), gen, b"hello")[0]),
        },
        "other_gen_chunk": {
            "gen": bytes(range(0xB0, 0xC0)).hex(),
            "id": content_id(seal_chunk(seed, bytes(range(0xB0, 0xC0)), b"hello")[0]),
        },
        "read_text": read_text(site, 2, key),
        "files": [
            {"path": path, "media_type": kind, "size": size, "salt": salt}
            for path, kind, size, salt in sizes
        ],
        "version": version(seed, gen, key, 2, 7, "Family \u201cphotographs\u201d", files),
        # The same number again, as after a crash, with another title. This
        # one has the two characters that JSON writes with a backslash.
        "again": version(seed, gen, key, 2, 7, 'Family "2" \\ again', files),
        "hello": version(seed, gen, key, 1, 1, "", small),
        # 600 empty files with long paths: a manifest of two chunks.
        "wide": version(seed, gen, key, 2**40, 2**33, "x" * 80, wide),
    }
    print(json.dumps(document, indent=1, ensure_ascii=True))


if __name__ == "__main__":
    main()

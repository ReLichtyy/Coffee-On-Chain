//! Keccak-256 with the original Keccak padding (what Soroban's
//! `crypto().keccak256` and Ethereum compute), not NIST SHA3-256, whose
//! padding differs. The ACTA vault factory derives every vault address with
//! it (`modules::rewards::vault_address`). No crate in the tree implements
//! it, and this is the whole algorithm: one permutation and a sponge.
//! Checked against published vectors and `@noble/hashes` in the tests.

/// Bytes absorbed per permutation for a 256-bit output (1600 - 2 * 256 bits).
const RATE: usize = 136;

const ROUND_CONSTANTS: [u64; 24] = [
    0x0000_0000_0000_0001,
    0x0000_0000_0000_8082,
    0x8000_0000_0000_808A,
    0x8000_0000_8000_8000,
    0x0000_0000_0000_808B,
    0x0000_0000_8000_0001,
    0x8000_0000_8000_8081,
    0x8000_0000_0000_8009,
    0x0000_0000_0000_008A,
    0x0000_0000_0000_0088,
    0x0000_0000_8000_8009,
    0x0000_0000_8000_000A,
    0x0000_0000_8000_808B,
    0x8000_0000_0000_008B,
    0x8000_0000_0000_8089,
    0x8000_0000_0000_8003,
    0x8000_0000_0000_8002,
    0x8000_0000_0000_0080,
    0x0000_0000_0000_800A,
    0x8000_0000_8000_000A,
    0x8000_0000_8000_8081,
    0x8000_0000_0000_8080,
    0x0000_0000_8000_0001,
    0x8000_0000_8000_8008,
];

/// Rotation of each lane visited by the combined rho and pi steps, in the
/// order of [`PI_LANES`].
const RHO_OFFSETS: [u32; 24] = [1, 3, 6, 10, 15, 21, 28, 36, 45, 55, 2, 14, 27, 41, 56, 8, 25, 43, 62, 18, 39, 61, 20, 44];
const PI_LANES: [usize; 24] = [10, 7, 11, 17, 18, 3, 5, 16, 8, 21, 24, 4, 15, 23, 19, 13, 12, 2, 20, 14, 22, 9, 6, 1];

/// Keccak-f[1600] on a state of 25 lanes, lane `(x, y)` at index `x + 5 * y`.
fn permute(state: &mut [u64; 25]) {
    for round_constant in ROUND_CONSTANTS {
        // Theta: xor every lane with the parities of two neighbour columns.
        let mut parity = [0u64; 5];
        for (x, p) in parity.iter_mut().enumerate() {
            *p = state[x] ^ state[x + 5] ^ state[x + 10] ^ state[x + 15] ^ state[x + 20];
        }
        for x in 0..5 {
            let d = parity[(x + 4) % 5] ^ parity[(x + 1) % 5].rotate_left(1);
            for y in 0..5 {
                state[x + 5 * y] ^= d;
            }
        }
        // Rho and pi: rotate each lane and move it to its new position.
        let mut carried = state[1];
        for (lane, offset) in PI_LANES.iter().zip(RHO_OFFSETS) {
            let next = state[*lane];
            state[*lane] = carried.rotate_left(offset);
            carried = next;
        }
        // Chi: the only non-linear step, row by row.
        for y in 0..5 {
            let row = [state[5 * y], state[5 * y + 1], state[5 * y + 2], state[5 * y + 3], state[5 * y + 4]];
            for x in 0..5 {
                state[5 * y + x] = row[x] ^ (!row[(x + 1) % 5] & row[(x + 2) % 5]);
            }
        }
        // Iota.
        state[0] ^= round_constant;
    }
}

/// Xors a full `RATE`-byte block into the state, little-endian lanes.
fn absorb(state: &mut [u64; 25], block: &[u8; RATE]) {
    let (lanes, _) = block.as_chunks::<8>();
    for (lane, bytes) in state.iter_mut().zip(lanes) {
        *lane ^= u64::from_le_bytes(*bytes);
    }
    permute(state);
}

/// Keccak-256 of `data`.
pub fn keccak256(data: &[u8]) -> [u8; 32] {
    let mut state = [0u64; 25];
    let (blocks, tail) = data.as_chunks::<RATE>();
    for block in blocks {
        absorb(&mut state, block);
    }
    // Keccak padding (pad10*1 with the 0x01 domain bit): the two marks share
    // a byte when only one byte of the block is left.
    let mut last = [0u8; RATE];
    last[..tail.len()].copy_from_slice(tail);
    last[tail.len()] ^= 0x01;
    last[RATE - 1] ^= 0x80;
    absorb(&mut state, &last);

    let mut out = [0u8; 32];
    let (chunks, _) = out.as_chunks_mut::<8>();
    for (chunk, lane) in chunks.iter_mut().zip(state) {
        *chunk = lane.to_le_bytes();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stellar_tx::hex;

    #[test]
    fn known_vectors() {
        // Published Keccak-256 vectors (the same as Ethereum's).
        assert_eq!(hex(&keccak256(b"")), "c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470");
        assert_eq!(hex(&keccak256(b"abc")), "4e03657aea45a94fc7d47ba826c8d667c0d1e6e33a64a036ec44f58fa12d6c45");
    }

    #[test]
    fn block_boundaries_match_noble_hashes() {
        // Computed with keccak_256 from @noble/hashes 1.x: one byte short of
        // a block (both padding marks in one byte), exactly one block (a
        // whole padding block), and more than one block.
        assert_eq!(hex(&keccak256(&[b'a'; 135])), "34367dc248bbd832f4e3e69dfaac2f92638bd0bbd18f2912ba4ef454919cf446");
        assert_eq!(hex(&keccak256(&[b'a'; 136])), "a6c4d403279fe3e0af03729caada8374b5ca54d8065329a3ebcaeb4b60aa386e");
        assert_eq!(hex(&keccak256(&[b'a'; 200])), "96ea54061def936c4be90b518992fdc6f12f535068a256229aca54267b4d084d");
    }
}

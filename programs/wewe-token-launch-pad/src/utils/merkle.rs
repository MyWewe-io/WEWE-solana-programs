use anchor_lang::prelude::*;
use anchor_lang::solana_program::hash::hashv;

// M-01: balance-snapshot Merkle tree.
//
// The off-chain snapshot service captures every backer's token balance at ONE fixed slot,
// builds this tree, and submits only the 32-byte root on-chain. Each settlement then proves
// its own (backer, balance) leaf against that root, so the balance a backer is scored on is
// fixed at the snapshot instant and cannot change between settlements. Passing tokens to
// another wallet after the snapshot does not alter either party's proven balance, which closes
// the double-count / collusion path and makes payouts independent of settlement order.
//
// Hashing (must match the off-chain builder exactly):
//   leaf  = sha256(0x00 || backer_pubkey(32) || balance_le(8))      // base units
//   node  = sha256(0x01 || min(a,b) || max(a,b))                    // sorted pair
// Domain-separation bytes (0x00 for leaves, 0x01 for internal nodes) prevent a proof element
// from being reinterpreted as a leaf (second-preimage). Sorting each pair removes the need to
// carry left/right direction flags in the proof.

/// Leaf hash for one backer's snapshot balance (in the mint's base units).
pub fn snapshot_leaf(backer: &Pubkey, balance: u64) -> [u8; 32] {
    hashv(&[&[0x00u8], backer.as_ref(), &balance.to_le_bytes()]).to_bytes()
}

/// Recompute the root from a leaf and its proof, folding sorted pairs upward.
pub fn compute_root(leaf: [u8; 32], proof: &[[u8; 32]]) -> [u8; 32] {
    let mut computed = leaf;
    for sibling in proof {
        computed = if computed <= *sibling {
            hashv(&[&[0x01u8], &computed, sibling]).to_bytes()
        } else {
            hashv(&[&[0x01u8], sibling, &computed]).to_bytes()
        };
    }
    computed
}

/// True when `leaf` is a member of the tree committed to by `root`.
pub fn verify_proof(root: [u8; 32], leaf: [u8; 32], proof: &[[u8; 32]]) -> bool {
    compute_root(leaf, proof) == root
}

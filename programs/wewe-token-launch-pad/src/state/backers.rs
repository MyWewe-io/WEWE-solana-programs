use anchor_lang::prelude::*;

#[account]
#[derive(InitSpace)]
pub struct Backers {
    pub claim_amount: u64,
    pub initial_airdrop_received: bool,
    pub settle_cycle: u8,
    pub claimed_upto: u8,
    pub deposit_amount: u64,
    // L-02: records that this receipt has already released its wallet-wide backing slot.
    // The slot is released exactly once (first airdrop); a multisig reset + replacement
    // airdrop must not decrement the wallet-wide active count a second time.
    pub slot_released: bool,
}

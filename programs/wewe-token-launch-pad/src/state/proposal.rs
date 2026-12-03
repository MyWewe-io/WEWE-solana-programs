use anchor_lang::prelude::*;

#[account]
#[derive(InitSpace)]
pub struct Proposal {
    pub maker: Pubkey,
    pub mint_account: Pubkey,
    pub time_started: i64,
    pub bump: u8,
    pub is_rejected: bool,
    pub proposal_id: u64,
    pub is_pool_launched: bool,
    pub total_backers: u64,
    pub total_backing: u64,
    pub current_airdrop_cycle: u8,
    pub milestone_active: bool,
    pub milestone_units_assigned: u64,
    pub milestone_backers_weighted: u64,
    pub milestone_reputation_sum: u64,
    pub launch_timestamp: Option<i64>,
    pub emergency_unlocked: bool,
    // L-01: pool + position this proposal launched, bound at launch and enforced on
    // fee collection so a different launch's position cannot be paired with this proposal.
    // Pubkey::default() until first launch; cleared on reset and re-set on relaunch.
    pub pool: Pubkey,
    pub position: Pubkey,
    // M-05: per-milestone airdrop budget captured at launch, so a later global config
    // change cannot alter the rewards/thresholds of an already-launched proposal.
    pub milestone_budget: u64,
    // M-03: set by reset_pool_launch, cleared on a successful (re)launch. When set, launch
    // must not re-debit native SOL for backing (the WSOL vault already holds it staged),
    // otherwise a relaunch double-charges the shared native vault and drains pending proposals.
    pub is_relaunch: bool,
    // M-01: Merkle root over (backer, balance) captured off-chain at ONE fixed slot for the
    // current milestone round. Settlement proves each backer's balance against this root
    // instead of reading a live token balance per transaction, so balances can no longer be
    // double-counted by passing the same tokens between backers across separate settlements.
    // All-zero until set_milestone_snapshot is called for the round; re-zeroed at each start.
    pub milestone_snapshot_root: [u8; 32],
    // M-01: the slot the snapshot was taken at, recorded for auditability of the captured set.
    pub milestone_snapshot_slot: u64,
    #[max_len(32)]
    pub token_name: String,
    #[max_len(10)]
    pub token_symbol: String,
    #[max_len(200)]
    pub token_uri: String,
}

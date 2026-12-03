use crate::{
    errors::ProposalError,
    event::MilestoneSnapshotSet,
    state::{config::Configs, proposal::Proposal},
};
use anchor_lang::prelude::*;

#[derive(Accounts)]
pub struct SetMilestoneSnapshot<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,

    #[account(mut)]
    pub proposal: Account<'info, Proposal>,

    pub config: Account<'info, Configs>,
}

impl<'info> SetMilestoneSnapshot<'info> {
    // M-01: record the balance-snapshot root for the active milestone round. The off-chain
    // service reads every backer's balance at a single slot, builds the Merkle tree, and
    // submits the root here BEFORE any backer is settled this round. Settlement then proves
    // each balance against this root, so every balance comes from the one snapshot instant.
    pub fn handle_set_milestone_snapshot(&mut self, root: [u8; 32], slot: u64) -> Result<()> {
        require!(self.proposal.is_pool_launched, ProposalError::TargetNotMet);
        require!(
            self.proposal.milestone_active,
            ProposalError::NoMilestoneActive
        );
        // A non-zero root means it was already set for this round. Disallow overwriting once
        // any settlement could have begun; the round is reset only by start_milestone.
        require!(
            self.proposal.milestone_snapshot_root == [0u8; 32],
            ProposalError::SnapshotRootAlreadySet
        );
        // Must be set before any backer is settled, so the whole round scores against one root.
        require!(
            self.proposal.milestone_backers_weighted == 0,
            ProposalError::SnapshotRootAlreadySet
        );
        // A zero root is the "unset" sentinel and cannot be a real commitment.
        require!(root != [0u8; 32], ProposalError::InvalidSnapshotProof);

        self.proposal.milestone_snapshot_root = root;
        self.proposal.milestone_snapshot_slot = slot;

        emit!(MilestoneSnapshotSet {
            proposal: self.proposal.key(),
            cycle: self.proposal.current_airdrop_cycle,
            slot,
            root,
        });
        Ok(())
    }
}

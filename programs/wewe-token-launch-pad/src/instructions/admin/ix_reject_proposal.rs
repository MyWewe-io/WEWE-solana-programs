use anchor_lang::prelude::*;

use crate::{errors::ProposalError, event::ProposalRejected, state::{config::Configs, proposal::Proposal}};

#[derive(Accounts)]
pub struct RejectProposal<'info> {
    pub authority: Signer<'info>,
    #[account(mut)]
    pub proposal: Account<'info, Proposal>,
    #[account(seeds = [b"config"], bump)]
    pub config: Account<'info, Configs>,
}

impl<'info> RejectProposal<'info> {
    pub fn handle_reject_proposal(&mut self) -> Result<()> {
        require!(
            !self.proposal.is_pool_launched,
            ProposalError::PoolAlreadyLaunched
        );
        // F-03: reject during a reset (`is_relaunch == true`). Otherwise reject_proposal would
        // succeed on a resetting proposal and let backers refund native SOL from the shared vault
        // while the recovery backing still sits in the WSOL vault.
        require!(!self.proposal.is_relaunch, ProposalError::PoolAlreadyLaunched);
        require!(!self.proposal.is_rejected, ProposalError::ProposalRejected);
        self.proposal.is_rejected = true;

        emit!(ProposalRejected {
            maker: self.proposal.maker,
            proposal_address: self.proposal.key(),
            mint_account: self.proposal.mint_account.key(),
        });

        Ok(())
    }
}

use anchor_lang::{
    prelude::*,
    system_program::{transfer, Transfer},
};
use anchor_spl::token::{Mint, TokenAccount};

use crate::{
    const_pda,
    constant::{
        seeds::{BACKER, BACKER_PROPOSAL_COUNT, VAULT_AUTHORITY},
        *,
    },
    errors::ProposalError,
    event::ProposalBacked,
    state::{backers::Backers, backer_proposal_count::BackerProposalCount, proposal::Proposal, config::Configs},
};

#[derive(Accounts)]
pub struct Contribute<'info> {
    #[account(mut)]
    pub backer: Signer<'info>,

    #[account(mut)]
    pub proposal: Account<'info, Proposal>,

    /// CHECK: vault authority
    #[account(
        mut,
        seeds = [VAULT_AUTHORITY.as_ref()],
        bump,
    )]
    pub vault_authority: SystemAccount<'info>,

    #[account(
        mut,
        address = const_pda::const_authority::MINT,
    )]
    pub mint: Account<'info, Mint>,

    #[account(
        associated_token::mint = mint,
        associated_token::authority = backer,
        constraint = user_token_account.amount == 1 @ ProposalError::NotAuthorised,
    )]
    pub user_token_account: Account<'info, TokenAccount>,

    #[account(
        init,
        payer = backer,
        seeds = [BACKER, proposal.key().as_ref(), backer.key().as_ref()],
        bump,
        space = ANCHOR_DISCRIMINATOR + Backers::INIT_SPACE,
    )]
    pub backer_account: Account<'info, Backers>,

    #[account(
        init_if_needed,
        payer = backer,
        seeds = [BACKER_PROPOSAL_COUNT, backer.key().as_ref()],
        bump,
        space = ANCHOR_DISCRIMINATOR + BackerProposalCount::INIT_SPACE,
    )]
    pub backer_proposal_count: Account<'info, BackerProposalCount>,

    pub system_program: Program<'info, System>,

    pub config: Account<'info, Configs>,
}

impl<'info> Contribute<'info> {
    pub fn handle_deposit_sol(&mut self) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let elapsed = now.saturating_sub(self.proposal.time_started);

        require!(
            self.backer.key() != self.proposal.maker,
            ProposalError::CantBackOwnProposal
        );
        
        require!(elapsed <= SECONDS_TO_DAYS * 3, ProposalError::BackingEnded);
        require!(!self.proposal.is_rejected, ProposalError::ProposalRejected);
        require!(
            !self.proposal.is_pool_launched,
            ProposalError::PoolAlreadyLaunched
        );
        // F-03: reject new backing during a reset (`is_relaunch == true`). reset_pool_launch
        // stages recovery backing in the WSOL vault and clears is_pool_launched; create_pool
        // skips native->WSOL wrapping for a relaunch, so native SOL deposited now would never
        // move to the WSOL vault and would strand in / double-charge the shared native vault.
        require!(!self.proposal.is_relaunch, ProposalError::PoolAlreadyLaunched);
        require!(
            self.proposal.total_backers < MAXIMUM_BACKERS,
            ProposalError::BackingGoalReached
        );

        // Initialize backer_proposal_count if it was just created
        if self.backer_proposal_count.backer == Pubkey::default() {
            self.backer_proposal_count.backer = self.backer.key();
            self.backer_proposal_count.active_count = 0;
        }

        // Verify the backer matches
        require!(
            self.backer_proposal_count.backer == self.backer.key(),
            ProposalError::IncorrectAccount
        );

        // Check if backer has reached max backed proposals
        require!(
            self.backer_proposal_count.active_count < self.config.max_backed_proposals,
            ProposalError::MaxBackedProposalsReached
        );

        let amount = self.config.amount_to_raise_per_user;
        
        let program_id = self.system_program.to_account_info();

        transfer(
            CpiContext::new(
                program_id.clone(),
                Transfer {
                    from: self.backer.to_account_info(),
                    to: self.vault_authority.to_account_info(),
                },
            ),
            amount,
        )?;

        self.backer_account.initial_airdrop_received = false;
        self.backer_account.deposit_amount = amount;
        self.proposal.total_backing = self
            .proposal
            .total_backing
            .checked_add(amount)
            .ok_or(ProposalError::NumericalOverflow)?;
        self.proposal.total_backers = self
            .proposal
            .total_backers
            .checked_add(1)
            .ok_or(ProposalError::NumericalOverflow)?;
        self.backer_account.settle_cycle = 0;

        // Increment the backer's active proposal count
        
        // TODO: proposal backing should be full amount but withhold the fees still
        self.backer_proposal_count.active_count = self
            .backer_proposal_count
            .active_count
            .checked_add(1)
            .ok_or(ProposalError::NumericalOverflow)?;

        emit!(ProposalBacked {
            backer: self.backer.key(),
            proposal_backed: self.proposal.key(),
            backer_account: self.backer_account.key(),
            backing_amount: amount, // Full transferred amount
        });

        Ok(())
    }
}

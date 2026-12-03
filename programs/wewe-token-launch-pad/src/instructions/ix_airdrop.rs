use crate::{
    const_pda::const_authority::VAULT_BUMP,
    constant::{seeds::{BACKER, BACKER_PROPOSAL_COUNT, TOKEN_VAULT, VAULT_AUTHORITY}, MINT_DECIMALS},
    errors::ProposalError,
    event::AirdropClaimed,
    state::{backers::Backers, backer_proposal_count::BackerProposalCount, proposal::Proposal, config::Configs},
};
use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::AssociatedToken,
    token::{Mint, Token, TokenAccount, Transfer},
};

#[derive(Accounts)]
pub struct Airdrop<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,

    /// CHECK: backer
    pub backer: AccountInfo<'info>,
    pub proposal: Account<'info, Proposal>,

    /// CHECK: vault authority
    #[account(
        mut,
        seeds = [
            VAULT_AUTHORITY.as_ref(),
        ],
        bump,
    )]
    pub vault_authority: UncheckedAccount<'info>,

    #[account(
        mut,
        address = proposal.mint_account @ ProposalError::MintDoesNotMatchProposal,
    )]
    pub mint_account: Account<'info, Mint>,

    #[account(
        mut,
        seeds = [TOKEN_VAULT, vault_authority.key().as_ref(), mint_account.key().as_ref()],
        token::mint = mint_account,
        token::authority = vault_authority,
        bump,
    )]
    pub token_vault: Account<'info, TokenAccount>,

    #[account(
        mut,
        seeds = [BACKER, proposal.key().as_ref(), backer.key().as_ref()],
        bump,
    )]
    pub backer_account: Account<'info, Backers>,

    #[account(
        mut,
        seeds = [BACKER_PROPOSAL_COUNT, backer.key().as_ref()],
        bump,
    )]
    pub backer_proposal_count: Account<'info, BackerProposalCount>,

    #[account(
        init_if_needed,
        payer = payer,
        associated_token::mint = mint_account,
        associated_token::authority = backer,
    )]
    pub backer_token_account: Account<'info, TokenAccount>,

    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
    pub config: Account<'info, Configs>,
}

impl<'info> Airdrop<'info> {
    pub fn handle_airdrop(&mut self) -> Result<()> {
        require!(self.proposal.is_pool_launched, ProposalError::TargetNotMet);
        require!(
            !self.backer_account.initial_airdrop_received,
            ProposalError::AirdropAlreadyRecived
        );

        let signer_seeds: &[&[&[u8]]] = &[&[VAULT_AUTHORITY, &[VAULT_BUMP]]];

        // M-05: use the per-milestone budget captured on the proposal at launch, not the live
        // global config, so the initial airdrop matches the terms the proposal launched under.
        let amount = self.proposal.milestone_budget // TOTAL_AIRDROP_AMOUNT_PER_MILESTONE recorded at launch
            .checked_div(self.proposal.total_backers)
            .ok_or(ProposalError::NumericalOverflow)?;

        anchor_spl::token::transfer(
            CpiContext::new_with_signer(
                self.token_program.to_account_info(),
                Transfer {
                    from: self.token_vault.to_account_info(),
                    to: self.backer_token_account.to_account_info(),
                    authority: self.vault_authority.to_account_info(),
                },
                signer_seeds,
            ),
            amount * 10u64.pow(MINT_DECIMALS as u32),
        )?;

        self.backer_account.initial_airdrop_received = true;

        // Decrement the backer's active proposal count since the pool is launched
        // and the proposal is no longer "active" in the backing phase.
        // L-02: release the wallet-wide backing slot exactly once per receipt. A multisig reset
        // can clear `initial_airdrop_received` to allow a replacement airdrop (e.g. after a
        // relaunch assigns a new mint); without this guard that replacement would decrement the
        // wallet-wide active count a second time, letting the wallet exceed the backing cap.
        if !self.backer_account.slot_released {
            self.backer_account.slot_released = true;
            if self.backer_proposal_count.active_count > 0 {
                self.backer_proposal_count.active_count = self
                    .backer_proposal_count
                    .active_count
                    .checked_sub(1)
                    .ok_or(ProposalError::NumericalOverflow)?;
            }
        }
        emit!(AirdropClaimed {
            proposal_address: self.proposal.key(),
            backer: self.backer.key(),
            backer_account: self.backer_account.key(),
            mint_account: self.mint_account.key(),
            vault_account: self.token_vault.key(),
            recipient_account: self.backer_token_account.key(),
            amount,
        });

        Ok(())
    }
}

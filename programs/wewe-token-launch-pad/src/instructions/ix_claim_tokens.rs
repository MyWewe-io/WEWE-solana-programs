use crate::{
    const_pda::const_authority::VAULT_BUMP,
    constant::{
        seeds::{BACKER, TOKEN_VAULT, VAULT_AUTHORITY},
        MINT_DECIMALS,
    },
    errors::ProposalError,
    event::AirdropClaimed,
    state::{backers::Backers, proposal::Proposal},
};
use anchor_lang::prelude::*;
use anchor_spl::{
    associated_token::AssociatedToken,
    token::{Mint, Token, TokenAccount, Transfer},
};

#[derive(Accounts)]
pub struct Claim<'info> {
    #[account(mut)]
    pub backer: Signer<'info>,
    pub proposal: Account<'info, Proposal>,

    /// CHECK: vault authority
    #[account(
        mut,
        seeds = [
            VAULT_AUTHORITY.as_ref(),
        ],
        bump,
    )]
    pub vault_authority: SystemAccount<'info>,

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
        init_if_needed,
        payer = backer,
        associated_token::mint = mint_account,
        associated_token::authority = backer,
    )]
    pub backer_token_account: Account<'info, TokenAccount>,

    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
}

impl<'info> Claim<'info> {
    pub fn handler_claim_milestone_reward(&mut self) -> Result<()> {
        require!(self.proposal.is_pool_launched, ProposalError::TargetNotMet);

        let signer_seeds: &[&[&[u8]]] = &[&[VAULT_AUTHORITY, &[VAULT_BUMP]]];

        let pow = 10u64
            .checked_pow(MINT_DECIMALS as u32)
            .ok_or(ProposalError::NumericalOverflow)?;

        // L-04: claim up to the whole-token amount the vault can currently cover, rather than
        // requiring the entire recorded balance in one transfer. Credits accumulate across
        // milestone rounds and milestone burns draw from the same vault; a privileged action
        // (an extra round, a budget increase, a repeated airdrop) can leave the vault unable to
        // pay the full outstanding balance. Previously that made the whole claim revert, blocking
        // even earlier rounds' rewards that the vault could have paid. Partial claims unblock
        // those; the unpaid remainder stays on the receipt for a later claim.
        let requested_whole = self.backer_account.claim_amount;
        let vault_whole = self.token_vault.amount.saturating_div(pow);
        let claimable_whole = requested_whole.min(vault_whole);
        let claim_amount = claimable_whole
            .checked_mul(pow)
            .ok_or(ProposalError::NumericalOverflow)?;

        if claim_amount > 0 {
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
                claim_amount,
            )?;
        }

        // Reduce the recorded balance by what was actually paid; any shortfall remains claimable.
        self.backer_account.claim_amount = requested_whole
            .checked_sub(claimable_whole)
            .ok_or(ProposalError::NumericalOverflow)?;
        // Only advance claimed_upto once the receipt is fully paid out.
        if self.backer_account.claim_amount == 0 {
            self.backer_account.claimed_upto = self.backer_account.settle_cycle;
        }

        emit!(AirdropClaimed {
            proposal_address: self.proposal.key(),
            backer: self.backer.key(),
            backer_account: self.backer_account.key(),
            mint_account: self.mint_account.key(),
            vault_account: self.token_vault.key(),
            recipient_account: self.backer_token_account.key(),
            amount: claim_amount,
        });

        Ok(())
    }
}

use crate::{
    const_pda::const_authority::VAULT_BUMP,
    constant::{seeds::*, treasury},
    errors::ProposalError,
    event::BackerRefunded,
    state::{backers::Backers, backer_proposal_count::BackerProposalCount, proposal::Proposal, config::Configs},
};
use anchor_lang::prelude::*;

#[derive(Accounts)]
pub struct Refund<'info> {
    /// CHECK:
    #[account(mut)]
    pub backer: AccountInfo<'info>,

    #[account(mut)]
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

    /// CHECK: WEWE treasury account
    #[account(
        mut,
        address = treasury::ID,
    )]
    pub wewe_treasury: UncheckedAccount<'info>,

    #[account(
        mut,
        seeds = [BACKER, proposal.key().as_ref(), backer.key().as_ref()],
        bump,
        close = backer,
    )]
    pub backer_account: Account<'info, Backers>,

    #[account(
        mut,
        seeds = [BACKER_PROPOSAL_COUNT, backer.key().as_ref()],
        bump,
    )]
    pub backer_proposal_count: Account<'info, BackerProposalCount>,

    pub system_program: Program<'info, System>,
    pub config: Account<'info, Configs>,
}

impl<'info> Refund<'info> {
    pub fn handle_refund(&mut self) -> Result<()> {
        require!(self.proposal.is_rejected, ProposalError::BackingNotEnded);
        
        // M-02: refund the exact principal recorded on the receipt at deposit time, NOT the
        // current global `amount_to_raise_per_user`. The configure authority can reprice future
        // launches while refunds are outstanding; using the live price would pay out more or
        // less than was deposited, and on a multi-backer proposal the first refund could drain
        // other backers' principal (or fail outright). `deposit_amount` is what ix_back_token
        // recorded and what was added to `total_backing`.
        let deposited_amount = self.backer_account.deposit_amount;
        
        // Get refund fee basis points with validation
        // If uninitialized (likely 0 or garbage), default to 0 to avoid overflow
        let fee_bps = if self.config.refund_fee_basis_points > 10000 {
            0u16 // Safety: if value is unreasonable, default to 0
        } else {
            self.config.refund_fee_basis_points
        };
        
        // Get the actual vault balance and verify we have enough
        // Note: The vault_authority account must maintain rent-exempt balance
        // Solana will prevent transferring all lamports to keep account rent-exempt
        let vault_balance = self.vault_authority.lamports();
        let total_to_transfer = deposited_amount;
        
        // Ensure vault has sufficient balance (must be >= what we need to transfer)
        // The actual requirement is that vault_balance >= total_to_transfer
        // Solana will automatically ensure rent-exempt minimum remains
        require!(
            vault_balance >= total_to_transfer,
            ProposalError::NumericalOverflow
        );
        
        // Calculate refund amount and fee
        // Fee is calculated as a percentage (from config) of the deposited amount
        // Formula: fee = deposited_amount * fee_bps / 10000
        //          refund_amount = deposited_amount - fee
        const BASIS_POINTS: u128 = 10000;
        let fee_bps_u128 = fee_bps as u128;
        
        // Calculate fee as percentage of deposited amount (using fee_bps from config)
        let wewe_fee_u128 = (deposited_amount as u128)
            .checked_mul(fee_bps_u128)
            .and_then(|n| n.checked_div(BASIS_POINTS))
            .ok_or(ProposalError::NumericalOverflow)?;
        
        let wewe_fee_to_collect: u64 = wewe_fee_u128
            .try_into()
            .map_err(|_| ProposalError::NumericalOverflow)?;
        
        // Calculate refund amount as deposit minus fee
        let refund_amount = deposited_amount
            .checked_sub(wewe_fee_to_collect)
            .ok_or(ProposalError::NumericalOverflow)?;
        
        // Verify the math: refund + fee should equal deposited_amount
        let total = refund_amount
            .checked_add(wewe_fee_to_collect)
            .ok_or(ProposalError::NumericalOverflow)?;
        require!(
            total == deposited_amount,
            ProposalError::NumericalOverflow
        );

        let signer_seeds: &[&[&[u8]]] = &[&[VAULT_AUTHORITY, &[VAULT_BUMP]]];

        // Transfer WEWE fee to treasury
        if wewe_fee_to_collect > 0 {
            anchor_lang::system_program::transfer(
                CpiContext::new_with_signer(
                    self.system_program.to_account_info(),
                    anchor_lang::system_program::Transfer {
                        from: self.vault_authority.to_account_info(),
                        to: self.wewe_treasury.to_account_info(),
                    },
                    signer_seeds,
                ),
                wewe_fee_to_collect,
            )?;
        }

        // Transfer remaining SOL to backer
        anchor_lang::system_program::transfer(
            CpiContext::new_with_signer(
                self.system_program.to_account_info(),
                anchor_lang::system_program::Transfer {
                    from: self.vault_authority.to_account_info(),
                    to: self.backer.to_account_info(),
                },
                signer_seeds,
            ),
            refund_amount,
        )?;

        // Update total_backing to reflect the deposited amount being removed
        // Note: total_backing tracks deposited_amount (amount_to_raise_per_user)
        let total_removed = deposited_amount;
        let old_total_backing = self.proposal.total_backing;
        
        // Verify we have enough backing before subtracting
        require!(
            old_total_backing >= total_removed,
            ProposalError::NumericalOverflow
        );
        
        self.proposal.total_backing = old_total_backing
            .checked_sub(total_removed)
            .ok_or(ProposalError::NumericalOverflow)?;

        // Decrement the backer's active proposal count
        if self.backer_proposal_count.active_count > 0 {
            self.backer_proposal_count.active_count = self
                .backer_proposal_count
                .active_count
                .checked_sub(1)
                .ok_or(ProposalError::NumericalOverflow)?;
        }

        emit!(BackerRefunded {
            backer: self.backer.key(),
            backer_account: self.backer_account.key(),
            proposal_address: self.proposal.key(),
            refund_amount,
            wewe_fee: wewe_fee_to_collect,
        });

        Ok(())
    }
}

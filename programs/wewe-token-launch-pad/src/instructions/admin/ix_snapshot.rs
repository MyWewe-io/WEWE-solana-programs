use crate::{
    constant::seeds::BACKER,
    errors::ProposalError,
    event::BackerMilestoneSettled,
    state::{backers::Backers, config::Configs, proposal::Proposal},
};
use anchor_lang::prelude::*;
use anchor_spl::token::{Mint, TokenAccount};

#[derive(Accounts)]
pub struct SnapshotBacker<'info> {
    #[account(mut)]
    pub authority: Signer<'info>,

    #[account(mut)]
    pub proposal: Account<'info, Proposal>,

    /// CHECK: wallet being processed
    pub backer: UncheckedAccount<'info>,

    #[account(
        mut,
        seeds = [BACKER, proposal.key().as_ref(), backer.key().as_ref()],
        bump,
    )]
    pub backer_account: Account<'info, Backers>,

    #[account(constraint = mint_account.key() == proposal.mint_account @ ProposalError::NotOwner)]
    pub mint_account: Account<'info, Mint>,

    #[account(
        constraint = backer_token_account.mint  == mint_account.key() @ ProposalError::NotOwner,
        constraint = backer_token_account.owner == backer.key()      @ ProposalError::NotOwner,
    )]
    pub backer_token_account: Account<'info, TokenAccount>,
    pub config: Account<'info, Configs>,
}

impl<'info> SnapshotBacker<'info> {
    pub fn handle_snapshot(&mut self) -> Result<()> {
        require!(self.proposal.is_pool_launched, ProposalError::TargetNotMet);
        require!(
            self.proposal.milestone_active,
            ProposalError::NoMilestoneActive
        );

        let cur = self.proposal.current_airdrop_cycle;
        require!(
            cur > self.backer_account.settle_cycle,
            ProposalError::AmountAlreadyUpdated
        );
        // M-05: use the per-milestone budget captured on the proposal at launch, not the
        // current global config value. A later configure-authority change to the global
        // budget must not retroactively alter the rewards or thresholds of an already-
        // launched proposal.
        let per = self
            .proposal
            .milestone_budget //TOTAL_AIRDROP_AMOUNT_PER_MILESTONE recorded at launch
            .checked_div(self.proposal.total_backers)
            .ok_or(ProposalError::NumericalOverflow)?;
        // L-06: a budget smaller than the backer count makes `per == 0`, which would then be
        // used as the ratio denominator and panic on division by zero. Reject explicitly.
        require!(per > 0, ProposalError::InvalidMilestoneBudget);

        let pow = 10u64
            .checked_pow(self.mint_account.decimals as u32)
            .ok_or(ProposalError::NumericalOverflow)?;

        // M-04: evaluate the holding ratio in the mint's smallest units with u128, so a balance
        // that meets a tier threshold by a fraction of a whole token is not truncated down into
        // a lower tier (losing an entire reward tier). `per` and `claim_amount` are whole-token
        // units and are scaled to base units by `pow`.
        let per_units = (per as u128).saturating_mul(pow as u128);
        let expected_units = per_units.saturating_mul(cur as u128);
        // Rewards earned at prior milestones but not yet claimed are owed to the backer (not
        // sold), so they count as "held". `claim_amount` is the exact unclaimed whole-token
        // amount as it stands BEFORE this round's credit is added below; capture it now so it
        // can also feed the reputation score (L-03) consistently.
        let prior_claim = self.backer_account.claim_amount;
        let actual_units = (self.backer_token_account.amount as u128)
            .saturating_add((prior_claim as u128).saturating_mul(pow as u128));

        let bp = (actual_units.saturating_mul(10_000)).saturating_div(expected_units) as u64;
        let pct = tier_pct_from_bp(bp);

        let alloc_units = (per as u128)
            .saturating_mul(pct as u128)
            .checked_div(100)
            .ok_or(ProposalError::NumericalOverflow)? as u64;

        if alloc_units > 0 {
            self.backer_account.claim_amount = self
                .backer_account
                .claim_amount
                .checked_add(alloc_units)
                .ok_or(ProposalError::NumericalOverflow)?;
            self.proposal.milestone_units_assigned = self
                .proposal
                .milestone_units_assigned
                .checked_add(alloc_units)
                .ok_or(ProposalError::NumericalOverflow)?;
        }

        // Calculate reputation score for original holders only
        // Reputation score is based on current balance relative to original airdrop amount
        if self.backer_account.initial_airdrop_received && per > 0 {
            // L-03: count unclaimed prior rewards as held, exactly as the reward tier above does
            // (wallet balance + prior unclaimed credit). Using the wallet balance alone let the
            // milestone burn depend on whether the backer happened to claim before or after the
            // snapshot, even though their net holdings were identical. `prior_claim` is the
            // unclaimed amount BEFORE this round's credit.
            let held_base = self
                .backer_token_account
                .amount
                .saturating_div(pow)
                .saturating_add(prior_claim);
            // Calculate reputation score: (held * 100) / original_airdrop_amount, capped at 100
            let reputation_score = if held_base >= per {
                100u64
            } else {
                (held_base as u128)
                    .checked_mul(100)
                    .and_then(|n| n.checked_div(per as u128))
                    .ok_or(ProposalError::NumericalOverflow)? as u64
            };
            
            self.proposal.milestone_reputation_sum = self
                .proposal
                .milestone_reputation_sum
                .checked_add(reputation_score)
                .ok_or(ProposalError::NumericalOverflow)?;
        }

        self.backer_account.settle_cycle = cur;
        self.proposal.milestone_backers_weighted = self
            .proposal
            .milestone_backers_weighted
            .checked_add(1)
            .ok_or(ProposalError::NumericalOverflow)?;

        emit!(BackerMilestoneSettled {
            proposal: self.proposal.key(),
            backer: self.backer.key(),
            cycle: cur,
            alloc_units,
        });

        Ok(())
    }
}

fn tier_pct_from_bp(bp: u64) -> u8 {
    if bp >= 10_000 {
        100
    } else if bp >= 7_500 {
        75
    } else if bp >= 5_000 {
        50
    } else if bp >= 2_500 {
        25
    } else {
        0
    }
}

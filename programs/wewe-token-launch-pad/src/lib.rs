#![allow(unexpected_cfgs)]
use anchor_lang::prelude::*;

mod const_pda;
mod constant;
pub mod errors;
mod event;
pub mod instructions;
pub mod state;
mod utils;

use errors::*;
use instructions::*;
use utils::*;

declare_id!("DiBfVGvJ1c5ZrE1AcCpoiZYfVkPdaUtsjrUWEhwsJs9X");
#[program]
pub mod wewe_token_launch_pad {
    use super::*;

    // One-time migration to grow an existing Configs account to the current layout.
    // Gated to the program upgrade authority inside the handler (needs program_data).
    pub fn migrate_config(ctx: Context<MigrateConfig>) -> Result<()> {
        ctx.accounts.handle_migrate_config()
    }

    // Access control is enforced inside handle_set_config: it depends on the pre-write
    // stored configure_authority (bootstrap vs. rotate), which an #[access_control] attribute
    // cannot express cleanly.
    pub fn set_config(
        ctx: Context<SetConfig>,
        amount_to_raise_per_user: u64,
        total_mint: u64,
        total_pool_tokens: u64,
        maker_token_amount: u64,
        total_airdrop_amount_per_milestone: u64,
        min_backers: u64,
        max_backed_proposals: u64,
        refund_fee_basis_points: u16,
        admin_authority: Pubkey,
        configure_authority: Pubkey,
    ) -> Result<()> {
        ctx.accounts.handle_set_config(
            amount_to_raise_per_user,
            total_mint,
            total_pool_tokens,
            maker_token_amount,
            total_airdrop_amount_per_milestone,
            min_backers,
            max_backed_proposals,
            refund_fee_basis_points,
            admin_authority,
            configure_authority,
        )?;
        Ok(())
    }

    pub fn create_proposal(
        ctx: Context<CreateProposal>,
        token_name: String,
        token_symbol: String,
        token_uri: String,
    ) -> Result<()> {
        ctx.accounts.handle_create_proposal(token_name, token_symbol, token_uri, &ctx.bumps)
    }

    pub fn deposit_sol(ctx: Context<Contribute>) -> Result<()> {
        ctx.accounts.handle_deposit_sol()
    }

    pub fn refund(ctx: Context<Refund>) -> Result<()> {
        ctx.accounts.handle_refund()
    }

    pub fn create_pool(ctx: Context<DammV2>, sqrt_price: u128) -> Result<()> {
        ctx.accounts.handle_create_pool(sqrt_price)
    }

    pub fn claim_milestone_reward(ctx: Context<Claim>) -> Result<()> {
        ctx.accounts.handler_claim_milestone_reward()
    }

    #[access_control(check(&ctx.accounts.authority, &ctx.accounts.config))]
    pub fn reject_proposal(ctx: Context<RejectProposal>) -> Result<()> {
        ctx.accounts.handle_reject_proposal()
    }

    // TODO: Figure out if this is needed. Sensitive op — gated to the cold configure_authority.
    // #[access_control(check_configure_authority(&ctx.accounts.authority, &ctx.accounts.config))]
    // pub fn emergency_unlock(ctx: Context<EmergencyUnlock>) -> Result<()> {
    //     ctx.accounts.handle_emergency_unlock()
    // }

    // M-01: record the single-slot balance-snapshot root for the active milestone round, before
    // any backer is settled. The off-chain service captures all balances at one slot and submits
    // the Merkle root here.
    #[access_control(check(&ctx.accounts.authority, &ctx.accounts.config))]
    pub fn set_milestone_snapshot(
        ctx: Context<SetMilestoneSnapshot>,
        root: [u8; 32],
        slot: u64,
    ) -> Result<()> {
        ctx.accounts.handle_set_milestone_snapshot(root, slot)
    }

    // M-01: settle one backer against the proven snapshot balance instead of a live token
    // balance, so balances for the whole round come from one instant and cannot be double-counted.
    #[access_control(check(&ctx.accounts.authority, &ctx.accounts.config))]
    pub fn snapshot_backer_amount(
        ctx: Context<SnapshotBacker>,
        snapshot_balance: u64,
        snapshot_claim_amount: u64,
        proof: Vec<[u8; 32]>,
    ) -> Result<()> {
        ctx.accounts
            .handle_snapshot(snapshot_balance, snapshot_claim_amount, proof)
    }

    #[access_control(check(&ctx.accounts.authority, &ctx.accounts.config))]
    pub fn mint_soulbound_to_user(ctx: Context<MintSoulboundToUser>) -> Result<()> {
        ctx.accounts.handle_mint_soulbound_to_user(&ctx.bumps)
    }

    #[access_control(check(&ctx.accounts.payer, &ctx.accounts.config))]
    pub fn claim_pool_fee(ctx: Context<ClaimPositionFee>) -> Result<()> {
        ctx.accounts.handle_claim_position_fee()
    }

    #[access_control(check(&ctx.accounts.authority, &ctx.accounts.config))]
    pub fn initialise_milestone(ctx: Context<InitialiseMilestone>) -> Result<()> {
        ctx.accounts.handle_initialise_milestone()
    }

    #[access_control(check(&ctx.accounts.payer, &ctx.accounts.config))]
    pub fn airdrop(ctx: Context<Airdrop>) -> Result<()> {
        ctx.accounts.handle_airdrop()
    }

    #[access_control(check(&ctx.accounts.authority, &ctx.accounts.config))]
    pub fn end_milestone(ctx: Context<EndMilestone>) -> Result<()> {
        ctx.accounts.handle_end_milestone()
    }

    // Sensitive op — gated to the cold configure_authority (privilege split).
    #[access_control(check_configure_authority(&ctx.accounts.authority, &ctx.accounts.config))]
    pub fn reset_pool_launch(ctx: Context<ResetPoolLaunch>) -> Result<()> {
        ctx.accounts.handle_reset_pool_launch()
    }

    // Pinned to the Squads multisig vault (a PDA with no private key), NOT the
    // rotatable configure_authority — so a single compromised key can never
    // trigger a reset. Executable only via a Squads proposal + threshold approval.
    #[access_control(check_multisig(&ctx.accounts.authority))]
    pub fn reset_airdrop(ctx: Context<ResetAirdrop>) -> Result<()> {
        ctx.accounts.handle_reset_airdrop()
    }

}

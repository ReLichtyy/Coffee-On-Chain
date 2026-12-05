#![no_std]
//! CoffeeOnChain: tips ("coffees") for creators, paid in USDC on Stellar.
//!
//! Rules (see docs/decisiones):
//! - The contract never holds funds: `tip` moves USDC from the payer
//!   straight to the creator's wallet, in the same transaction (0002).
//! - Only what makes the wall verifiable goes on-chain: wallets, amount,
//!   date and public message. Name, photo and bio live off-chain (0003).
//! - `require_auth` on everything that moves money or changes a profile.

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, panic_with_error, token,
    Address, Env, String,
};

/// Ledgers close every ~5 s: 17,280 per day.
const DAY: u32 = 17_280;
const TTL: u32 = 60 * DAY;
const TTL_THRESHOLD: u32 = 30 * DAY;

const HANDLE_MIN: u32 = 3;
const HANDLE_MAX: u32 = 24;
const MESSAGE_MAX: u32 = 140;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    /// Handles must be 3 to 24 characters: a-z, 0-9 or underscore.
    InvalidHandle = 1,
    HandleTaken = 2,
    AlreadyRegistered = 3,
    NotRegistered = 4,
    InvalidAmount = 5,
    MessageTooLong = 6,
    /// A creator cannot tip themselves.
    SelfTip = 7,
}

/// The creator's on-chain profile: only what is needed to get paid and count.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Creator {
    pub owner: Address,
    pub handle: String,
    /// Price of one coffee, in token units (USDC has 7 decimals).
    pub price: i128,
    /// Number of tips received.
    pub tips: u32,
    /// Coffees received (amount / current price, at least 1 per tip).
    pub coffees: u32,
    /// Total received, in token units.
    pub total: i128,
}

/// What a supporter has given a creator so far. Used for the threshold
/// of the supporter credential (ACTA).
#[contracttype]
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Support {
    pub tips: u32,
    pub coffees: u32,
    pub total: i128,
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Token,
    Creators,
    Creator(Address),
    Handle(String),
    Support(Address, Address),
}

/// One tip. The wall is built by reading these events.
#[contractevent(topics = ["tip"])]
pub struct TipEvent {
    #[topic]
    pub creator: Address,
    #[topic]
    pub from: Address,
    pub amount: i128,
    pub coffees: u32,
    pub message: String,
}

#[contractevent(topics = ["register"])]
pub struct RegisterEvent {
    #[topic]
    pub creator: Address,
    pub handle: String,
    pub price: i128,
}

#[contract]
pub struct CoffeeOnChain;

#[contractimpl]
impl CoffeeOnChain {
    /// `token`: contract of the asset tips are paid in (USDC).
    /// Passed in because testnet and mainnet USDC are different contracts.
    pub fn __constructor(env: Env, token: Address) {
        env.storage().instance().set(&DataKey::Token, &token);
        env.storage().instance().set(&DataKey::Creators, &0u32);
    }

    /// Registers `owner` as a creator with a unique handle and the price of
    /// one coffee.
    pub fn register(env: Env, owner: Address, handle: String, price: i128) -> Creator {
        owner.require_auth();
        check_handle(&env, &handle);
        if price <= 0 {
            panic_with_error!(&env, Error::InvalidAmount);
        }
        let creator_key = DataKey::Creator(owner.clone());
        if env.storage().persistent().has(&creator_key) {
            panic_with_error!(&env, Error::AlreadyRegistered);
        }
        let handle_key = DataKey::Handle(handle.clone());
        if env.storage().persistent().has(&handle_key) {
            panic_with_error!(&env, Error::HandleTaken);
        }

        let creator = Creator {
            owner: owner.clone(),
            handle: handle.clone(),
            price,
            tips: 0,
            coffees: 0,
            total: 0,
        };
        save(&env, &creator_key, &creator);
        save(&env, &handle_key, &owner);

        let count: u32 = env.storage().instance().get(&DataKey::Creators).unwrap_or(0);
        env.storage().instance().set(&DataKey::Creators, &(count + 1));
        bump_instance(&env);

        RegisterEvent { creator: owner, handle, price }.publish(&env);
        creator
    }

    /// Changes the coffee price. Profile owner only.
    pub fn set_price(env: Env, owner: Address, price: i128) -> Creator {
        owner.require_auth();
        if price <= 0 {
            panic_with_error!(&env, Error::InvalidAmount);
        }
        let key = DataKey::Creator(owner);
        let mut creator = load_creator(&env, &key);
        creator.price = price;
        save(&env, &key, &creator);
        creator
    }

    /// Sends a tip: transfers `amount` of the token from `from` straight to
    /// `creator`'s wallet and emits the event for the wall.
    pub fn tip(env: Env, from: Address, creator: Address, amount: i128, message: String) -> Support {
        from.require_auth();
        if amount <= 0 {
            panic_with_error!(&env, Error::InvalidAmount);
        }
        if message.len() > MESSAGE_MAX {
            panic_with_error!(&env, Error::MessageTooLong);
        }
        if from == creator {
            panic_with_error!(&env, Error::SelfTip);
        }
        let creator_key = DataKey::Creator(creator.clone());
        let mut profile = load_creator(&env, &creator_key);

        // The money never passes through this contract.
        let token_id: Address = env.storage().instance().get(&DataKey::Token).unwrap();
        token::TokenClient::new(&env, &token_id).transfer(&from, &creator, &amount);

        let coffees = coffees_for(amount, profile.price);
        profile.tips += 1;
        profile.coffees += coffees;
        profile.total += amount;
        save(&env, &creator_key, &profile);

        let support_key = DataKey::Support(creator.clone(), from.clone());
        let mut support: Support = env.storage().persistent().get(&support_key).unwrap_or_default();
        support.tips += 1;
        support.coffees += coffees;
        support.total += amount;
        save(&env, &support_key, &support);
        bump_instance(&env);

        TipEvent { creator, from, amount, coffees, message }.publish(&env);
        support
    }

    // ------------------------------------------------------------ reads

    pub fn creator(env: Env, owner: Address) -> Option<Creator> {
        env.storage().persistent().get(&DataKey::Creator(owner))
    }

    /// Owner of a handle, if any.
    pub fn resolve(env: Env, handle: String) -> Option<Address> {
        env.storage().persistent().get(&DataKey::Handle(handle))
    }

    /// What `supporter` has given `creator` so far.
    pub fn support(env: Env, creator: Address, supporter: Address) -> Support {
        env.storage()
            .persistent()
            .get(&DataKey::Support(creator, supporter))
            .unwrap_or_default()
    }

    pub fn token(env: Env) -> Address {
        env.storage().instance().get(&DataKey::Token).unwrap()
    }

    pub fn creators(env: Env) -> u32 {
        env.storage().instance().get(&DataKey::Creators).unwrap_or(0)
    }
}

fn coffees_for(amount: i128, price: i128) -> u32 {
    let n = amount / price;
    if n < 1 {
        1
    } else if n > u32::MAX as i128 {
        u32::MAX
    } else {
        n as u32
    }
}

fn check_handle(env: &Env, handle: &String) {
    let len = handle.len();
    if !(HANDLE_MIN..=HANDLE_MAX).contains(&len) {
        panic_with_error!(env, Error::InvalidHandle);
    }
    let mut buf = [0u8; HANDLE_MAX as usize];
    handle.copy_into_slice(&mut buf[..len as usize]);
    for b in &buf[..len as usize] {
        let ok = b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_';
        if !ok {
            panic_with_error!(env, Error::InvalidHandle);
        }
    }
}

fn load_creator(env: &Env, key: &DataKey) -> Creator {
    match env.storage().persistent().get(key) {
        Some(c) => c,
        None => panic_with_error!(env, Error::NotRegistered),
    }
}

fn save<V: soroban_sdk::IntoVal<Env, soroban_sdk::Val>>(env: &Env, key: &DataKey, value: &V) {
    env.storage().persistent().set(key, value);
    env.storage().persistent().extend_ttl(key, TTL_THRESHOLD, TTL);
}

fn bump_instance(env: &Env) {
    env.storage().instance().extend_ttl(TTL_THRESHOLD, TTL);
}

#[cfg(test)]
mod test;

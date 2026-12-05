#![cfg(test)]
extern crate std;

use super::*;
use soroban_sdk::{
    testutils::Address as _,
    token::{StellarAssetClient, TokenClient},
    Address, Env, String,
};

const USDC: i128 = 10_000_000; // 7 decimals

struct Setup<'a> {
    env: Env,
    client: CoffeeOnChainClient<'a>,
    token: TokenClient<'a>,
    creator: Address,
    fan: Address,
}

fn setup<'a>() -> Setup<'a> {
    let env = Env::default();
    env.mock_all_auths();
    let issuer = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(issuer);
    let token = TokenClient::new(&env, &sac.address());
    let id = env.register(CoffeeOnChain, (sac.address(),));
    let client = CoffeeOnChainClient::new(&env, &id);
    let creator = Address::generate(&env);
    let fan = Address::generate(&env);
    StellarAssetClient::new(&env, &sac.address()).mint(&fan, &(100 * USDC));
    Setup { env, client, token, creator, fan }
}

fn assert_err<T: core::fmt::Debug, E: core::fmt::Debug>(r: Result<T, Result<soroban_sdk::Error, E>>, want: Error) {
    let got = r.err().expect("expected error").ok().expect("expected contract error");
    assert_eq!(got, soroban_sdk::Error::from_contract_error(want as u32));
}

fn s(env: &Env, v: &str) -> String {
    String::from_str(env, v)
}

#[test]
fn register_and_resolve() {
    let t = setup();
    let c = t.client.register(&t.creator, &s(&t.env, "ana_dev"), &(3 * USDC));
    assert_eq!(c.price, 3 * USDC);
    assert_eq!(t.client.resolve(&s(&t.env, "ana_dev")), Some(t.creator.clone()));
    assert_eq!(t.client.creators(), 1);
}

#[test]
fn tip_goes_straight_to_creator() {
    let t = setup();
    t.client.register(&t.creator, &s(&t.env, "ana"), &(3 * USDC));
    let support = t.client.tip(&t.fan, &t.creator, &(6 * USDC), &s(&t.env, "Gracias!"));

    assert_eq!(t.token.balance(&t.creator), 6 * USDC);
    assert_eq!(t.token.balance(&t.fan), 94 * USDC);
    assert_eq!(t.token.balance(&t.client.address), 0);
    assert_eq!(support.coffees, 2);

    let c = t.client.creator(&t.creator).unwrap();
    assert_eq!((c.tips, c.coffees, c.total), (1, 2, 6 * USDC));
}

#[test]
fn small_tip_counts_one_coffee() {
    let t = setup();
    t.client.register(&t.creator, &s(&t.env, "ana"), &(3 * USDC));
    let support = t.client.tip(&t.fan, &t.creator, &USDC, &s(&t.env, ""));
    assert_eq!(support.coffees, 1);
}

#[test]
fn support_accumulates() {
    let t = setup();
    t.client.register(&t.creator, &s(&t.env, "ana"), &(3 * USDC));
    t.client.tip(&t.fan, &t.creator, &(3 * USDC), &s(&t.env, ""));
    t.client.tip(&t.fan, &t.creator, &(9 * USDC), &s(&t.env, ""));
    let sup = t.client.support(&t.creator, &t.fan);
    assert_eq!((sup.tips, sup.coffees, sup.total), (2, 4, 12 * USDC));
}

#[test]
fn rejects_bad_handles() {
    let t = setup();
    for bad in ["ab", "Ana", "ana dev", "ana-dev", "aaaaaaaaaaaaaaaaaaaaaaaaa"] {
        let r = t.client.try_register(&t.creator, &s(&t.env, bad), &USDC);
        assert_err(r, Error::InvalidHandle);
    }
}

#[test]
fn handle_is_unique() {
    let t = setup();
    t.client.register(&t.creator, &s(&t.env, "ana"), &USDC);
    let r = t.client.try_register(&t.fan, &s(&t.env, "ana"), &USDC);
    assert_err(r, Error::HandleTaken);
    let r = t.client.try_register(&t.creator, &s(&t.env, "otra"), &USDC);
    assert_err(r, Error::AlreadyRegistered);
}

#[test]
fn rejects_invalid_tips() {
    let t = setup();
    t.client.register(&t.creator, &s(&t.env, "ana"), &USDC);
    let empty = s(&t.env, "");
    assert_err(t.client.try_tip(&t.fan, &t.creator, &0, &empty), Error::InvalidAmount);
    assert_err(t.client.try_tip(&t.creator, &t.creator, &USDC, &empty), Error::SelfTip);
    let long = s(&t.env, &"x".repeat(141));
    assert_err(t.client.try_tip(&t.fan, &t.creator, &USDC, &long), Error::MessageTooLong);
    let stranger = Address::generate(&t.env);
    assert_err(t.client.try_tip(&t.fan, &stranger, &USDC, &empty), Error::NotRegistered);
}

#[test]
fn set_price_requires_profile() {
    let t = setup();
    assert_err(t.client.try_set_price(&t.creator, &USDC), Error::NotRegistered);
    t.client.register(&t.creator, &s(&t.env, "ana"), &USDC);
    assert_eq!(t.client.set_price(&t.creator, &(5 * USDC)).price, 5 * USDC);
}

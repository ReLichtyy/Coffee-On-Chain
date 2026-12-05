import { Buffer } from "buffer";
import { Address } from "@stellar/stellar-sdk";
import {
  AssembledTransaction,
  Client as ContractClient,
  ClientOptions as ContractClientOptions,
  MethodOptions,
  Result,
  Spec as ContractSpec,
} from "@stellar/stellar-sdk/contract";
import type {
  u32,
  i32,
  u64,
  i64,
  u128,
  i128,
  u256,
  i256,
  Option,
  Timepoint,
  Duration,
} from "@stellar/stellar-sdk/contract";
export * from "@stellar/stellar-sdk";
export * as contract from "@stellar/stellar-sdk/contract";
export * as rpc from "@stellar/stellar-sdk/rpc";

if (typeof window !== "undefined") {
  //@ts-ignore Buffer exists
  window.Buffer = window.Buffer || Buffer;
}


export const networks = {
  testnet: {
    networkPassphrase: "Test SDF Network ; September 2015",
    contractId: "CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG",
  }
} as const

export const Errors = {
  /**
   * El handle tiene que ser de 3 a 24 caracteres: a-z, 0-9 o guion bajo.
   */
  1: {message:"InvalidHandle"},
  2: {message:"HandleTaken"},
  3: {message:"AlreadyRegistered"},
  4: {message:"NotRegistered"},
  5: {message:"InvalidAmount"},
  6: {message:"MessageTooLong"},
  /**
   * Un creador no puede invitarse un cafecito a sí mismo.
   */
  7: {message:"SelfTip"}
}


/**
 * Perfil on-chain del creador: solo lo necesario para cobrar y contar.
 */
export interface Creator {
  /**
 * Cafecitos recibidos (monto / precio vigente, mínimo 1 por propina).
 */
coffees: u32;
  handle: string;
  owner: string;
  /**
 * Precio de un cafecito, en unidades del token (USDC tiene 7 decimales).
 */
price: i128;
  /**
 * Cantidad de propinas recibidas.
 */
tips: u32;
  /**
 * Total recibido, en unidades del token.
 */
total: i128;
}


/**
 * Lo que un supporter lleva aportado a un creador. Sirve para el umbral
 * de la credencial de supporter (ACTA).
 */
export interface Support {
  coffees: u32;
  tips: u32;
  total: i128;
}



export interface Client {
  /**
   * Construct and simulate a tip transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   * Invita cafecitos: transfiere `amount` del token desde `from` directo a
   * la wallet de `creator` y deja el evento para el muro.
   */
  tip: ({from, creator, amount, message}: {from: string, creator: string, amount: i128, message: string}, options?: MethodOptions) => Promise<AssembledTransaction<Support>>

  /**
   * Construct and simulate a token transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   */
  token: (options?: MethodOptions) => Promise<AssembledTransaction<string>>

  /**
   * Construct and simulate a creator transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   */
  creator: ({owner}: {owner: string}, options?: MethodOptions) => Promise<AssembledTransaction<Option<Creator>>>

  /**
   * Construct and simulate a resolve transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   * Dueño de un handle, si existe.
   */
  resolve: ({handle}: {handle: string}, options?: MethodOptions) => Promise<AssembledTransaction<Option<string>>>

  /**
   * Construct and simulate a support transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   * Lo que `supporter` lleva aportado a `creator`.
   */
  support: ({creator, supporter}: {creator: string, supporter: string}, options?: MethodOptions) => Promise<AssembledTransaction<Support>>

  /**
   * Construct and simulate a creators transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   */
  creators: (options?: MethodOptions) => Promise<AssembledTransaction<u32>>

  /**
   * Construct and simulate a register transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   * Registra a `owner` como creador con un handle único y el precio de
   * su cafecito.
   */
  register: ({owner, handle, price}: {owner: string, handle: string, price: i128}, options?: MethodOptions) => Promise<AssembledTransaction<Creator>>

  /**
   * Construct and simulate a set_price transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   * Cambia el precio del cafecito. Solo el dueño del perfil.
   */
  set_price: ({owner, price}: {owner: string, price: i128}, options?: MethodOptions) => Promise<AssembledTransaction<Creator>>

}
export class Client extends ContractClient {
  static async deploy<T = Client>(
        /** Constructor/Initialization Args for the contract's `__constructor` method */
        {token}: {token: string},
    /** Options for initializing a Client as well as for calling a method, with extras specific to deploying. */
    options: MethodOptions &
      Omit<ContractClientOptions, "contractId"> & {
        /** The hash of the Wasm blob, which must already be installed on-chain. */
        wasmHash: Buffer | string;
        /** Salt used to generate the contract's ID. Passed through to {@link Operation.createCustomContract}. Default: random. */
        salt?: Buffer | Uint8Array;
        /** The format used to decode `wasmHash`, if it's provided as a string. */
        format?: "hex" | "base64";
      }
  ): Promise<AssembledTransaction<T>> {
    return ContractClient.deploy({token}, options)
  }
  constructor(public readonly options: ContractClientOptions) {
    super(
      new ContractSpec([ "AAAABAAAAAAAAAAAAAAABUVycm9yAAAAAAAABwAAAERFbCBoYW5kbGUgdGllbmUgcXVlIHNlciBkZSAzIGEgMjQgY2FyYWN0ZXJlczogYS16LCAwLTkgbyBndWlvbiBiYWpvLgAAAA1JbnZhbGlkSGFuZGxlAAAAAAAAAQAAAAAAAAALSGFuZGxlVGFrZW4AAAAAAgAAAAAAAAARQWxyZWFkeVJlZ2lzdGVyZWQAAAAAAAADAAAAAAAAAA1Ob3RSZWdpc3RlcmVkAAAAAAAABAAAAAAAAAANSW52YWxpZEFtb3VudAAAAAAAAAUAAAAAAAAADk1lc3NhZ2VUb29Mb25nAAAAAAAGAAAANlVuIGNyZWFkb3Igbm8gcHVlZGUgaW52aXRhcnNlIHVuIGNhZmVjaXRvIGEgc8OtIG1pc21vLgAAAAAAB1NlbGZUaXAAAAAABw==",
        "AAAAAQAAAERQZXJmaWwgb24tY2hhaW4gZGVsIGNyZWFkb3I6IHNvbG8gbG8gbmVjZXNhcmlvIHBhcmEgY29icmFyIHkgY29udGFyLgAAAAAAAAAHQ3JlYXRvcgAAAAAGAAAARENhZmVjaXRvcyByZWNpYmlkb3MgKG1vbnRvIC8gcHJlY2lvIHZpZ2VudGUsIG3DrW5pbW8gMSBwb3IgcHJvcGluYSkuAAAAB2NvZmZlZXMAAAAABAAAAAAAAAAGaGFuZGxlAAAAAAAQAAAAAAAAAAVvd25lcgAAAAAAABMAAABGUHJlY2lvIGRlIHVuIGNhZmVjaXRvLCBlbiB1bmlkYWRlcyBkZWwgdG9rZW4gKFVTREMgdGllbmUgNyBkZWNpbWFsZXMpLgAAAAAABXByaWNlAAAAAAAACwAAAB9DYW50aWRhZCBkZSBwcm9waW5hcyByZWNpYmlkYXMuAAAAAAR0aXBzAAAABAAAACZUb3RhbCByZWNpYmlkbywgZW4gdW5pZGFkZXMgZGVsIHRva2VuLgAAAAAABXRvdGFsAAAAAAAACw==",
        "AAAAAQAAAGtMbyBxdWUgdW4gc3VwcG9ydGVyIGxsZXZhIGFwb3J0YWRvIGEgdW4gY3JlYWRvci4gU2lydmUgcGFyYSBlbCB1bWJyYWwKZGUgbGEgY3JlZGVuY2lhbCBkZSBzdXBwb3J0ZXIgKEFDVEEpLgAAAAAAAAAAB1N1cHBvcnQAAAAAAwAAAAAAAAAHY29mZmVlcwAAAAAEAAAAAAAAAAR0aXBzAAAABAAAAAAAAAAFdG90YWwAAAAAAAAL",
        "AAAABQAAADNVbmEgcHJvcGluYS4gRWwgbXVybyBzZSBhcm1hIGxleWVuZG8gZXN0b3MgZXZlbnRvcy4AAAAAAAAAAAhUaXBFdmVudAAAAAEAAAADdGlwAAAAAAUAAAAAAAAAB2NyZWF0b3IAAAAAEwAAAAEAAAAAAAAABGZyb20AAAATAAAAAQAAAAAAAAAGYW1vdW50AAAAAAALAAAAAAAAAAAAAAAHY29mZmVlcwAAAAAEAAAAAAAAAAAAAAAHbWVzc2FnZQAAAAAQAAAAAAAAAAI=",
        "AAAABQAAAAAAAAAAAAAADVJlZ2lzdGVyRXZlbnQAAAAAAAABAAAACHJlZ2lzdGVyAAAAAwAAAAAAAAAHY3JlYXRvcgAAAAATAAAAAQAAAAAAAAAGaGFuZGxlAAAAAAAQAAAAAAAAAAAAAAAFcHJpY2UAAAAAAAALAAAAAAAAAAI=",
        "AAAAAAAAAHxJbnZpdGEgY2FmZWNpdG9zOiB0cmFuc2ZpZXJlIGBhbW91bnRgIGRlbCB0b2tlbiBkZXNkZSBgZnJvbWAgZGlyZWN0byBhCmxhIHdhbGxldCBkZSBgY3JlYXRvcmAgeSBkZWphIGVsIGV2ZW50byBwYXJhIGVsIG11cm8uAAAAA3RpcAAAAAAEAAAAAAAAAARmcm9tAAAAEwAAAAAAAAAHY3JlYXRvcgAAAAATAAAAAAAAAAZhbW91bnQAAAAAAAsAAAAAAAAAB21lc3NhZ2UAAAAAEAAAAAEAAAfQAAAAB1N1cHBvcnQA",
        "AAAAAAAAAAAAAAAFdG9rZW4AAAAAAAAAAAAAAQAAABM=",
        "AAAAAAAAAAAAAAAHY3JlYXRvcgAAAAABAAAAAAAAAAVvd25lcgAAAAAAABMAAAABAAAD6AAAB9AAAAAHQ3JlYXRvcgA=",
        "AAAAAAAAAB9EdWXDsW8gZGUgdW4gaGFuZGxlLCBzaSBleGlzdGUuAAAAAAdyZXNvbHZlAAAAAAEAAAAAAAAABmhhbmRsZQAAAAAAEAAAAAEAAAPoAAAAEw==",
        "AAAAAAAAAC5MbyBxdWUgYHN1cHBvcnRlcmAgbGxldmEgYXBvcnRhZG8gYSBgY3JlYXRvcmAuAAAAAAAHc3VwcG9ydAAAAAACAAAAAAAAAAdjcmVhdG9yAAAAABMAAAAAAAAACXN1cHBvcnRlcgAAAAAAABMAAAABAAAH0AAAAAdTdXBwb3J0AA==",
        "AAAAAAAAAAAAAAAIY3JlYXRvcnMAAAAAAAAAAQAAAAQ=",
        "AAAAAAAAAFBSZWdpc3RyYSBhIGBvd25lcmAgY29tbyBjcmVhZG9yIGNvbiB1biBoYW5kbGUgw7puaWNvIHkgZWwgcHJlY2lvIGRlCnN1IGNhZmVjaXRvLgAAAAhyZWdpc3RlcgAAAAMAAAAAAAAABW93bmVyAAAAAAAAEwAAAAAAAAAGaGFuZGxlAAAAAAAQAAAAAAAAAAVwcmljZQAAAAAAAAsAAAABAAAH0AAAAAdDcmVhdG9yAA==",
        "AAAAAAAAADlDYW1iaWEgZWwgcHJlY2lvIGRlbCBjYWZlY2l0by4gU29sbyBlbCBkdWXDsW8gZGVsIHBlcmZpbC4AAAAAAAAJc2V0X3ByaWNlAAAAAAAAAgAAAAAAAAAFb3duZXIAAAAAAAATAAAAAAAAAAVwcmljZQAAAAAAAAsAAAABAAAH0AAAAAdDcmVhdG9yAA==",
        "AAAAAAAAAIdgdG9rZW5gOiBjb250cmF0byBkZWwgYWN0aXZvIGNvbiBxdWUgc2UgcGFnYW4gbGFzIHByb3BpbmFzIChVU0RDKS4KVmEgcG9yIHBhcsOhbWV0cm8gcG9ycXVlIFVTREMgZGUgdGVzdG5ldCB5IGRlIG1haW5uZXQgc29uIGRpc3RpbnRvcy4AAAAADV9fY29uc3RydWN0b3IAAAAAAAABAAAAAAAAAAV0b2tlbgAAAAAAABMAAAAA" ]),
      options
    )
  }
  public readonly fromJSON = {
    tip: this.txFromJSON<Support>,
        token: this.txFromJSON<string>,
        creator: this.txFromJSON<Option<Creator>>,
        resolve: this.txFromJSON<Option<string>>,
        support: this.txFromJSON<Support>,
        creators: this.txFromJSON<u32>,
        register: this.txFromJSON<Creator>,
        set_price: this.txFromJSON<Creator>
  }
}
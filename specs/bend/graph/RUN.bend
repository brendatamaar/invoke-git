# Runner for crates/graph/tests/conformance.rs (F3): reads one wire frame
# (WIRE.bend) from /dev/stdin and prints one verdict line per case.
#
# covers: crates/graph/tests/common/bend.rs (process protocol)
# sync: unconfirmed
#
# Output, mode 14 (law14): `<i> ok`, `<i> fail <code>` (REF.check_layout) or
#   `<i> pre <code>` (REF.pre_code, the caller contract), one line per case.
# Output, mode 0 (echo): one line `echo <hex>`, the frame decoded and encoded
#   again (WIRE.decode then WIRE.encode), as lowercase hex.
# A frame that does not decode, or an unknown mode, exits with an error.
#
# Only this file does IO. It imports the definitions PROOF.bend proves and
# copies none of them.
import Base
import ./REF.bend as R
import ./WIRE.bend as W

# Bytes as Nat, reversed (tail-recursive: a batch has millions of bytes).
def to_nats_rev(bs: List<&2, U32>, acc: List<&2, Nat>) -> List<&2, Nat>:
  match bs:
    case Nil{}:
      acc
    case Con{b, t}:
      to_nats_rev(t, U32.to_nat(b) <> acc)

def hex_digit(n: Nat) -> String:
  match n:
    case 0n:
      "0"
    case 1n:
      "1"
    case 2n:
      "2"
    case 3n:
      "3"
    case 4n:
      "4"
    case 5n:
      "5"
    case 6n:
      "6"
    case 7n:
      "7"
    case 8n:
      "8"
    case 9n:
      "9"
    case 10n:
      "a"
    case 11n:
      "b"
    case 12n:
      "c"
    case 13n:
      "d"
    case 14n:
      "e"
    case 15n:
      "f"
    case _:
      "?"

# Lowercase hex of the bytes whose reverse is `rbs`, in front of `acc`.
def hex_rev(rbs: List<&2, Nat>, acc: String) -> String:
  match rbs:
    case Nil{}:
      acc
    case Con{+b, t}:
      hex_rev(t, hex_digit(Nat.div(b, 16n)) ++ (hex_digit(Nat.mod(b, 16n)) ++ acc))

def verdict.fail(+i: Nat, code: Nat) -> String:
  match code:
    case 0n:
      Nat.show(i) ++ " ok\n"
    case 1n+p:
      Nat.show(i) ++ " fail " ++ Nat.show(1n+p) ++ "\n"

def verdict.k(+i: Nat, pre: Nat, +k: R.Case) -> String:
  match pre:
    case 0n:
      verdict.fail(i, R.check_layout(k))
    case 1n+p:
      Nat.show(i) ++ " pre " ++ Nat.show(1n+p) ++ "\n"

def verdicts(ks: List<&2, R.Case>, +i: Nat) -> List<&2, String>:
  match ks:
    case Nil{}:
      []
    case Con{+k, t}:
      verdict.k(i, R.pre_code(R.Case.commits(k)), k) <> verdicts(t, 1n+i)

def answer(+f: W.Frame) -> Maybe<&2, String>:
  match f:
    case W.Frame{0n, _}:
      Some{"echo " ++ hex_rev(List.reverse(&2, Nat, W.encode(f)), "\n")}
    case W.Frame{14n, ks}:
      Some{String.concat(verdicts(ks, 0n))}
    case _:
      None{}

def reply.answer(m: Maybe<&2, String>) -> IO(Unit):
  match m:
    case None{}:
      IO.die(Unit, 2, "error: unknown mode")
    case Some{s}:
      IO.write(s)

def reply(m: Maybe<&2, W.Frame>) -> IO(Unit):
  match m:
    case None{}:
      IO.die(Unit, 2, "error: input is not a valid IGCF frame")
    case Some{f}:
      reply.answer(answer(f))

def finish(p: File & Result<&1, &1, U32 & String, List<&2, U32>>) -> IO(Unit):
  match p:
    case (f, r):
      do IO<Unit>:
        File.close(f)
        bs : List<&2, U32> <- IO.pass(List<&2, U32>, r)
        reply(W.decode(List.reverse(&2, Nat, to_nats_rev(bs, []))))

def main() -> IO(Unit):
  do IO<Unit>:
    f : File <- IO.try(File, File.open("/dev/stdin", "r"))
    p : File & Result<&1, &1, U32 & String, List<&2, U32>> <- File.read_bytes(f, 1073741824)
    finish(p)

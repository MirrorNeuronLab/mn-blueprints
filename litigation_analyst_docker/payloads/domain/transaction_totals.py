"""Reconcile already cited, deduplicated postings within each ledger and currency."""

from decimal import Decimal


def reconcile(groups):
    transactions = []
    for reference, currency, ledger, rows in groups:
        postings = [r for r in rows if r["event_type"] in {"posting", "reversal"}]
        net = sum((Decimal(r["amount"]) for r in postings), Decimal(0))
        recorded = [r["amount"] for r in rows if r["event_type"] == "net_balance"]
        approved = [r["amount"] for r in rows if r["event_type"] == "approved"]
        requested = [r["amount"] for r in rows if r["event_type"] == "requested"]
        difference = (
            str(Decimal(requested[0]) - Decimal(approved[0]))
            if len(approved) == len(requested) == 1
            else None
        )
        transactions.append(
            {
                "transaction_ref": reference,
                "currency": currency,
                "ledger_id": ledger,
                "posting_reversal_net": str(net) if postings else None,
                "recorded_net_values": recorded,
                "net_matches_recorded": all(net == Decimal(n) for n in recorded)
                if postings and recorded
                else None,
                "request_minus_approval": difference,
                "evidence_ids": list(
                    dict.fromkeys(i for r in rows for i in r["evidence_ids"])
                ),
                "qualification": "Arithmetic over the supplied, counsel-labelled records only. Duplicate content is not corroboration. Ledger net does not establish bank settlement, loss, intent or liability.",
            }
        )
    return transactions

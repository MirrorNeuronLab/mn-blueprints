"""WIT export for litigation_analyst."""

from wit_world import exports
from policy_wire import invoke
from domain.transaction_totals import reconcile


class LedgerTotals(exports.LedgerTotals):
    def reconcile(self, arguments_json):
        return invoke(reconcile, arguments_json)

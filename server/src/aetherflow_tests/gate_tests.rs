//! The read-word rule for connectors that are not catalog apps (plain MCP servers), through `review::review`.
//! Catalog apps (Notion, GitHub, Slack, Vercel, Gmail...) go through `plugins_gate` first, which keeps the simple name rule on purpose
//! (see `plugins::tests::unknown_tools_count_as_a_change`); changing that is a separate decision.
use crate::review::{review, Facts, Verdict};

const MUST_ASK: &[&str] = &[
    "get_and_send_all", "list_and_delete", "search_and_forward", "get_then_post_public", "getAndSendAll", "get_reply_all", "getReplyAll", "get-reply-all", "get_post_all", "list_share_all", "get_pay_all", "get_post_now", "get_reMove", "get_canCel", "get_rePly_All", "get_poSt_all", "get_drOp", "GET_AND_SEND_ALL", "get_and_delete_repo",
    "list_files_erase", "get_payall", "list_wipeall", "fetch_page_erase", "get_postnow", "search_replyall", "get_wallet_withdraw", "get_exec",
    "get_dеlete_all", "get_sеnd_all", "list_pаy_invoice", "get_ѕend_all", "get_ｓend", "loo\u{212a}up_user", "getAndPayInvoice", "getAndSendAll", "send_all__list_y", "delete_repo__get_status", "get_de\u{200b}lete_all", "get_deléte_all",
];
const MAY_GO: &[&str] = &[
    "get_message", "get_thread", "list_labels", "search_threads", "read_file_content", "list_events", "get_file_metadata", "get_draft", "get_label",
    "search_docs", "fetch_page", "query_logs", "describe_table", "lookup_user", "list_drafts", "get_access_to_vercel_url", "get_refund", "get_purchase_quote", "get_checkout_session", "get_publishable_keys", "get_execution", "list_charges", "get_post", "looKup_user", "get_post_allergies", "get_reply_count", "get_pay_status",
];

#[test]
fn the_approval_card_never_waves_a_send_through_on_any_app() {
    for app in ["acme", "my_crm", "internal-tools"] {
        for t in MUST_ASK {
            let tool = format!("mcp__{app}__{t}");
            assert!(review(&tool, &serde_json::json!({}), &Facts::default()) != Verdict::Allow, "review lets '{tool}' go ahead");
        }
        for t in MAY_GO {
            let tool = format!("mcp__{app}__{t}");
            assert!(review(&tool, &serde_json::json!({}), &Facts::default()) == Verdict::Allow, "review now asks for the plain read '{tool}'");
        }
    }
}

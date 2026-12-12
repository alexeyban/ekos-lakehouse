---
mart: revenue_by_customer_month
grain: [customer, month]
dimensions:
  customer: payment.customer_id
  month: month of payment.payment_date
measures:
  payments: count of payment.payment_id
  revenue: sum of payment.amount
---
What each customer paid per month. Used by finance for monthly revenue per customer.

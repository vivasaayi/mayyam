CREATE TABLE observed_orders (
    order_id BIGINT PRIMARY KEY,
    order_total NUMERIC NOT NULL,
    notes TEXT
);

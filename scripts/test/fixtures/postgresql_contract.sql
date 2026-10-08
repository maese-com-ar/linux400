-- Architecture experiment only; this is not the Linux/400 catalog schema.
CREATE SCHEMA l400_probe;
SET search_path = l400_probe;
CREATE TABLE stock (
    member text NOT NULL,
    rrn bigint GENERATED ALWAYS AS IDENTITY,
    sku varchar(10) NOT NULL,
    quantity numeric(15,3) NOT NULL CHECK (quantity >= 0),
    PRIMARY KEY (member, rrn),
    UNIQUE (member, sku)
);
CREATE TABLE orders (
    member text NOT NULL,
    rrn bigint GENERATED ALWAYS AS IDENTITY,
    customer varchar(10) NOT NULL,
    sku varchar(10) NOT NULL,
    total numeric(31,2) NOT NULL,
    PRIMARY KEY (member, rrn),
    FOREIGN KEY (member, sku) REFERENCES stock(member, sku)
);
CREATE INDEX orders_by_customer ON orders(member, customer, rrn);
CREATE VIEW first_orders AS SELECT rrn, customer, sku, total FROM orders WHERE member = 'FIRST';
CREATE TABLE journal (
    sequence bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    relation_name text NOT NULL,
    operation text NOT NULL,
    before_image jsonb,
    after_image jsonb
);
CREATE FUNCTION capture_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO l400_probe.journal(relation_name, operation, before_image, after_image)
        VALUES(TG_TABLE_NAME, TG_OP, to_jsonb(OLD), to_jsonb(NEW));
    RETURN NULL;
END;
$$;
CREATE TRIGGER stock_journal AFTER INSERT OR UPDATE OR DELETE ON stock
    FOR EACH ROW EXECUTE FUNCTION capture_change();
CREATE TRIGGER orders_journal AFTER INSERT OR UPDATE OR DELETE ON orders
    FOR EACH ROW EXECUTE FUNCTION capture_change();
INSERT INTO stock(member, sku, quantity) VALUES ('FIRST', 'ITEM', 100), ('SECOND', 'ITEM', 200);
INSERT INTO orders(member, customer, sku, total)
    VALUES ('FIRST', 'C001', 'ITEM', 10.10), ('FIRST', 'C001', 'ITEM', 20.20);

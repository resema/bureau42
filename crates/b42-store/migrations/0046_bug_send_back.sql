-- #187: the owner's send-back note outlives the step's input, which a rejected
-- fix overwrites. The other two columns say what the fix did about a note that
-- asks for a test.
alter table bugs
    add column owner_note text,
    add column owner_new_tests text[] not null default '{}',
    add column owner_test_added boolean not null default false;

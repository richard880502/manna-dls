-- Issue #267, part 3: Google sign-in replaces invite codes. Every account signs in with a bound
-- Google account (or one the PI assigned an Email to), so the codes and their hashes go.
DROP TABLE invite_codes;

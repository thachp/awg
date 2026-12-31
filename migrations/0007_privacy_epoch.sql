-- This primary snapshot marker must agree with the independent privacy DB.
CREATE TABLE privacy_epoch (
 singleton INTEGER PRIMARY KEY CHECK(singleton=1),
 epoch INTEGER NOT NULL CHECK(epoch>=0)
);
INSERT INTO privacy_epoch VALUES (1,0);

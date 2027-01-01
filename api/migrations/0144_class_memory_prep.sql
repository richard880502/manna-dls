CREATE TABLE class_memory_skip (
 memory_id bigint NOT NULL REFERENCES class_memory ON DELETE CASCADE,
 target text NOT NULL,
 PRIMARY KEY(memory_id,target)
);
CREATE INDEX class_memory_source ON class_memory_events(teacher_id,class_id,(details->>'target'),id DESC) WHERE action='retrieve';
